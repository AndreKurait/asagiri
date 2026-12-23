//! The managed builder: one BuildKit (moby/buildkit) in a privileged
//! container the daemon makes itself on first need, its cache in a named
//! volume. It starts when a build wants it and stops after a few idle
//! minutes, so between builds it costs nothing.
//!
//! It is the same container buildx's docker-container builder `asagiri-build`
//! uses (`buildx_buildkit_asagiri-build0`, cache volume `…_state`), so caches
//! from before carry over and there is one builder, not two: with buildx,
//! `docker build` reaches it through `buildctl dial-stdio` (builds.rs sets
//! that builder up); without buildx, the docker CLI, Compose and SDKs send
//! the classic `POST /build`, which [`build`] runs here with `buildctl`.
//! Either way BuildKit keeps the build in its history, which the window's
//! Builds view reads (through buildx, so only where buildx is installed).

use std::io::{self, BufReader, Read};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use asagiri_image::{Client, Platform, Reference};
use asagiri_proto::Stream;

use super::api::{self, Next};
use super::engine::{Engine, Error, ExecConfig, Status};
use super::http::{self, Request};

mod clean_path_bytes;
mod extra_host_name_end;
mod parents;

use clean_path_bytes::clean_path_bytes;
use extra_host_name_end::extra_host_name_end;

/// The image buildx's docker-container driver runs, by the tag it uses.
pub const IMAGE: &str = "moby/buildkit:buildx-stable-1";
/// What a fresh pull fetches: that tag's index on 2026-10-30 (BuildKit
/// 0.2x), pinned so every Asagiri builds with the same BuildKit. Stored under
/// [`IMAGE`].
const PINNED: &str = "moby/buildkit@sha256:cec9f139f45e93c5c69c60f8b07cfad9f43f4ef6b6a6cd917527fea5ff2e3dea";
/// Verified `linux/amd64` and `linux/arm64` config digests of [`PINNED`].
const PINNED_CONFIGS: [&str; 2] = [
    "sha256:27933730df224df80c41f4e5a9b33fa78831a79fd31903df3bb7deb49363422f",
    "sha256:f27f9c00a3aca2c219642d1500610eade3ddcb6b873ea8847852ab156663d32f",
];

fn is_pinned(store: &asagiri_image::Store, i: &asagiri_image::Image) -> bool {
    PINNED_CONFIGS.contains(&i.config_digest.as_str()) && store.check_image(i).is_ok()
}

/// True when an existing builder container had `/usr/bin/buildkit-qemu-x86_64`
/// replaced with a 0-byte file by `hide_amd64_qemu` under an earlier Rosetta
/// session, so switching to a non-Rosetta backend (such as HVF) recreates the
/// container (keeping its cache volume) and restores QEMU emulation for amd64.
fn amd64_qemu_is_hidden(engine: &Engine, id: &str) -> bool {
    let Ok(stream) = engine.copy(id, asagiri_proto::copy_op::STAT, &format!("/usr/bin/{AMD64_QEMU}"), 0) else {
        return false;
    };
    let Ok(mut f) = stream.try_clone_file() else {
        return false;
    };
    let Ok(frame) = api::guest_frame(&mut f) else {
        return false;
    };
    matches!(asagiri_proto::decode(&frame), Ok(asagiri_proto::Msg::CopyStat { entry, .. }) if entry.size == 0)
}

fn builder_usable(engine: &Engine, id: &str) -> bool {
    container_is_pinned(engine, id) && (asagiri_vmm::rosetta_installed() || !amd64_qemu_is_hidden(engine, id))
}

fn container_is_pinned(engine: &Engine, id: &str) -> bool {
    engine.with(id, |c| PINNED_CONFIGS.contains(&c.spec.image_id.as_str())).unwrap_or(false)
}
/// Marks the managed backend. Its record stays inspectable by its existing
/// Buildx name, but it is not listed or pruned as a user's container.
const LABEL: &str = "dev.asagiri.builder";
/// Per build: the context and registry logins, in the builder's own /tmp.
const WORK: &str = "/tmp/asagiri-build";
/// Largest bare Dockerfile (a body that isn't an archive) read into memory.
const MAX_DOCKERFILE: u64 = 8 << 20;
const GB: u64 = 1 << 30;

/// Builds running now; the idle watch never stops the builder under one.
static BUILDS: AtomicUsize = AtomicUsize::new(0);
// Unknown after daemon restart until the first admitted start. Only a trust
// update with no admitted Busy lease may make an established builder pending.
static TRUST_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// When the builder was last seen busy (Unix seconds; 0 = not seen running).
static LAST_USE: AtomicU64 = AtomicU64::new(0);
/// Builds with a `buildid`: (build id, builder container, work dir).
static CANCELLABLE: Mutex<Vec<(String, String, String)>> = Mutex::new(Vec::new());
/// Making, starting and stopping the builder, one at a time. Never held
/// across a pull of its image, which [`PULL`] keeps to one at a time.
static ENSURE: Mutex<()> = Mutex::new(());
/// Pulling the BuildKit image. Apart from [`ENSURE`]: on a slow network
/// the pull takes minutes, and buildx looking for its container (which it
/// gives 20 s) or the idle watch must not wait for it.
static PULL: Mutex<()> = Mutex::new(());
/// `buildx_buildkit_asagiri-build0`: buildx's name for the BuildKit container
/// of builder `asagiri-build`'s first node.
pub fn container_name() -> String {
    format!("buildx_buildkit_{}0", crate::builds::BUILDER.get())
}

fn volume_name() -> String {
    format!("{}_state", container_name())
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The builder container, if there is one: (id, status).
fn find(engine: &Engine) -> Option<(String, Status)> {
    let name = container_name();
    engine.each(|c| (c.name == name).then(|| (c.id.clone(), c.status))).into_iter().next()
}

// --- Settings ----------------------------------------------------------

fn settings_path() -> Option<std::path::PathBuf> {
    super::state_dir().ok().map(|d| d.join("builder.json"))
}

fn settings() -> Value {
    settings_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
}

/// Returns `host_statvfs` capped by `vm_cap` when both are non-zero (macOS),
/// falling back to `vm_cap` if host capacity could not be read.
fn disk_total_with(host_statvfs: u64, vm_cap: Option<u64>) -> u64 {
    match (host_statvfs, vm_cap.filter(|&c| c > 0)) {
        (0, Some(cap)) => cap,
        (host, Some(cap)) => host.min(cap),
        (host, None) => host,
    }
}

/// The disk the daemon's state is on, capped by the guest VM disk on macOS (0 if unknown).
fn disk_total() -> u64 {
    let host = super::state_dir()
        .ok()
        .and_then(|d| std::ffi::CString::new(d.as_os_str().as_encoded_bytes()).ok())
        .map_or(0, |dir| {
            // SAFETY: statvfs fills the zeroed struct for a valid C path.
            unsafe {
                let mut s: libc::statvfs = std::mem::zeroed();
                if libc::statvfs(dir.as_ptr(), &mut s) != 0 {
                    0
                } else {
                    (s.f_blocks as u64).saturating_mul(s.f_frsize as u64)
                }
            }
        });
    let vm_cap = cfg!(target_os = "macos").then(|| super::engine::vm_disk_gb().saturating_mul(GB));
    disk_total_with(host, vm_cap)
}

/// The build cache's default cap: a tenth of the disk, at most 20 GB.
fn default_cache(disk: u64) -> u64 {
    if disk == 0 { 20 * GB } else { (disk / 10).clamp(GB, 20 * GB) }
}

fn cache_limit_from(env_gb: Option<u64>, settings_gb: Option<u64>, disk: impl FnOnce() -> u64) -> u64 {
    if let Some(g) = env_gb.filter(|g| *g > 0) {
        return g.saturating_mul(GB);
    }
    if let Some(g) = settings_gb.filter(|g| *g > 0) {
        return g.saturating_mul(GB);
    }
    default_cache(disk())
}

/// The build cache's cap in bytes: `ASAGIRI_BUILD_CACHE_GB`, else Settings
/// (`builder.json`), else [`default_cache`]. BuildKit's garbage collector keeps the cache under it.
pub fn cache_limit() -> u64 {
    let env_gb = std::env::var("ASAGIRI_BUILD_CACHE_GB").ok().and_then(|v| v.parse::<u64>().ok());
    let settings_gb = settings()["cache_gb"].as_u64();
    cache_limit_from(env_gb, settings_gb, disk_total)
}

/// Seconds without a build before the builder stops: `ASAGIRI_BUILDER_IDLE_SECS`,
/// else Settings, else five minutes. 0 keeps it running.
pub fn idle_secs() -> u64 {
    std::env::var("ASAGIRI_BUILDER_IDLE_SECS").ok().and_then(|v| v.parse().ok()).or_else(|| settings()["idle_secs"].as_u64()).unwrap_or(300)
}

/// Entitlements a build may be granted beyond `network.host` (Settings
/// `entitlements`, as dockerd's `builder.entitlements`): none by default,
/// so `--allow security.insecure` is refused unless the user turned it on.
pub fn entitlements_setting() -> Vec<String> {
    settings()["entitlements"].as_array().into_iter().flatten().filter_map(|e| e.as_str().map(str::to_owned)).collect()
}

/// Whether `asagiri build` tries Asagiri's own builder first (Settings `native`,
/// `asagiri builder use forge|buildkit`): off by default, so builds stay on
/// BuildKit until the user turns it on. A build's `--builder` and
/// `ASAGIRI_NATIVE_BUILD` come first (nativebuild.rs).
pub fn native_setting() -> bool {
    native_of(&settings())
}

fn native_of(settings: &Value) -> bool {
    settings["native"].as_bool().unwrap_or(false)
}

/// buildkitd.toml, written at each start: the garbage collector's limits and
/// isolated bridge networking for OCI `RUN` steps (#1479).
/// BuildKit 0.17+ `[worker.oci]` keys: `gc = true`, `reservedSpace`,
/// `maxUsedSpace`, `minFreeSpace`, and `networkMode = "bridge"`.
/// `registries` is the mirror's part (mirror.rs): Asagiri's own images for `FROM`.
fn config_toml(limit: u64, registries: &str) -> String {
    format!(
        "# Written by Asagiri each time its builder starts (Settings: the build cache's size).\n[worker.oci]\n  gc = true\n  networkMode = \"bridge\"\n  reservedSpace = {}\n  maxUsedSpace = {limit}\n  minFreeSpace = \"10%\"\n{registries}",
        limit / 4
    )
}

/// `GET /asagiri/builder`: the settings and the builder's state.
pub fn settings_report(engine: &Engine) -> Value {
    let s = settings();
    let state = find(engine).map(|(_, st)| st.as_str()).unwrap_or("none");
    let forge = crate::forge_mgr::status_json(super::state_dir().ok().as_deref());
    json!({
        "cache_gb": s["cache_gb"], "default_cache_gb": default_cache(disk_total()) / GB, "cache_limit": cache_limit(),
        "idle_secs": idle_secs(), "native": native_setting(), "native_env": std::env::var("ASAGIRI_NATIVE_BUILD").ok(), "image": IMAGE, "container": container_name(), "volume": volume_name(), "state": state,
        "overridden": std::env::var_os("ASAGIRI_BUILD_CACHE_GB").is_some() || std::env::var_os("ASAGIRI_BUILDER_IDLE_SECS").is_some(),
        "forge": forge,
    })
}

/// `GET /asagiri/builder/check`: checks the standalone `asagiri-forge` release feed.
pub fn check_forge_update() -> Result<Value, Error> {
    let c = crate::forge_mgr::check_update().map_err(Error::Io)?;
    Ok(json!({
        "installed": c.installed,
        "current": c.current,
        "latest": c.latest,
        "update_available": c.update_available,
        "notes": c.notes,
        "notes_url": c.notes_url,
        "size": c.size,
    }))
}

/// `POST /asagiri/builder/update`: downloads, verifies, and atomically installs
/// the latest `asagiri-forge` binary, hot-swapping any running worker.
pub fn update_forge(engine: &Engine) -> Result<Value, Error> {
    let bin = crate::forge_mgr::install_latest().map_err(Error::Io)?;
    let mut rep = settings_report(engine);
    rep["updated_to"] = json!(bin.version);
    Ok(rep)
}

/// `POST /asagiri/builder` `{"cache_gb": 20 | null, "idle_secs": 300, "native":
/// true}`: null or 0 is the default cap, used from the builder's next start;
/// `native` from the next `asagiri build`.
pub fn set_settings(req: &Request, engine: &Engine) -> Result<(), Error> {
    let Some(path) = settings_path() else {
        return Err(Error::Io(io::Error::other("HOME is not set")));
    };
    let builds = &BUILDS;
    set_settings_with(
        req,
        &path,
        cache_limit,
        || builds.load(Ordering::Relaxed) == 0,
        || {
            if let Err(e) = refresh(engine) {
                crate::diag::warn!("builder not refreshed after a cache limit change", error = format!("{e:?}"));
            }
        },
    )
}

fn set_settings_with(
    req: &Request,
    path: &std::path::Path,
    limit: impl Fn() -> u64,
    no_active_builds: impl FnOnce() -> bool,
    on_cache_change: impl FnOnce(),
) -> Result<(), Error> {
    let before_limit = limit();
    let body: Value = serde_json::from_slice(&req.body).map_err(|e| Error::BadRequest(format!("invalid JSON: {e}")))?;
    let mut s: Value = std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    match &body["cache_gb"] {
        Value::Null if body.get("cache_gb").is_some() => s["cache_gb"] = Value::Null,
        Value::Null => {}
        v => {
            let gb = v.as_u64().filter(|g| *g <= 100_000).ok_or_else(|| Error::BadRequest("cache_gb must be a whole number of GB".into()))?;
            s["cache_gb"] = if gb == 0 { Value::Null } else { gb.into() };
        }
    }
    match &body["native"] {
        Value::Null => {}
        Value::Bool(b) => s["native"] = (*b).into(),
        _ => return Err(Error::BadRequest("native must be true or false".into())),
    }
    if !body["idle_secs"].is_null() {
        s["idle_secs"] = body["idle_secs"].as_u64().filter(|v| *v <= 7 * 86400).ok_or_else(|| Error::BadRequest("idle_secs must be 0 to 604800".into()))?.into();
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(Error::Io)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, s.to_string()).and_then(|()| std::fs::rename(&tmp, path)).map_err(Error::Io)?;
    if limit() != before_limit && no_active_builds() {
        on_cache_change();
    }
    Ok(())
}

// --- The container -------------------------------------------------------

/// The BuildKit image, pulled (by [`PINNED`]) if missing or if any local
/// [`IMAGE`] tag does not match [`PINNED_CONFIGS`] and its verified layers.
fn ensure_image(engine: &Engine, say: &mut dyn FnMut(&str)) -> Result<asagiri_image::Image, Error> {
    if let Some(i) = engine.image(IMAGE)?.filter(|i| is_pinned(&engine.store, i)) {
        return Ok(i);
    }
    let _p = PULL.lock().unwrap_or_else(|e| e.into_inner());
    // Pulled meanwhile by whoever had the lock.
    if let Some(i) = engine.image(IMAGE)?.filter(|i| is_pinned(&engine.store, i)) {
        return Ok(i);
    }
    say(&format!("Pulling {IMAGE} for Asagiri's builder"));
    let _gc = engine.gc.job();
    let reference = Reference::parse(PINNED).map_err(|e| Error::Io(io::Error::other(e.to_string())))?;
    // Fetched, not pulled: its blobs stay held until the tagged record is
    // written. Recorded under the pinned reference first and tagged after,
    // a create in between could mark that record's layers unpacked and
    // evict their blobs, and the tagged copy, made before the marking, has
    // no diff_ids: its layers would have neither.
    let (pulled, pins) = Client::new()
        .fetch_tee(&engine.store, &reference, &Platform::host_linux(), &|_| {}, &asagiri_image::Cancel::new(), None)
        .map_err(|e| {
            let detail = super::api::format_registry_transport_error(&e, &reference.registry, true);
            Error::Io(io::Error::other(format!("pulling {IMAGE}: {detail}")))
        })?;
    if !is_pinned(&engine.store, &pulled) {
        drop(pins);
        for d in pulled.referenced_digests() {
            let _ = engine.store.remove_if_unused(d);
        }
        return Err(Error::Io(io::Error::other(format!("pulled {PINNED} did not match pinned BuildKit config"))));
    }
    let name = Reference::parse(IMAGE).map(|r| r.short()).unwrap_or_else(|_| IMAGE.to_owned());
    engine.store.put_image(pulled.tagged(name.clone()))?;
    drop(pins);
    // Known by its tag only: the blobs stay, the tagged record uses them.
    if pulled.name != name {
        let _ = engine.store.remove_image(&pulled.name);
    }
    crate::diag::info!("builder image pulled", image = IMAGE);
    engine.emit_image("pull", &pulled.config_digest, &name);
    engine
        .image(IMAGE)?
        .filter(|i| is_pinned(&engine.store, i))
        .ok_or_else(|| Error::Io(io::Error::other(format!("{IMAGE} vanished after its pull"))))
}

/// The body of the builder's create: what buildx's docker-container driver
/// makes (privileged, the state volume at /var/lib/buildkit, the same
/// buildkitd flag), without a restart policy, since it starts on demand,
/// keeping network, DNS and environment options when buildx creates the
/// builder container (`--driver-opt network=host`, `env.*`, #209).
fn create_body_from(requested: Option<&Value>) -> Value {
    let mut body = json!({
        "Image": IMAGE,
        "Cmd": ["--allow-insecure-entitlement=network.host"],
        "Labels": {LABEL: "1"},
        "HostConfig": {
            "Privileged": true,
            "CgroupParent": "/docker/buildx",
            "Mounts": [
                {"Type": "volume", "Source": volume_name(), "Target": "/var/lib/buildkit"},
                {"Type": "volume", "Source": asagiri_proto::BUILDKIT_SOCKET_VOLUME, "Target": "/run/buildkit"},
            ],
            "RestartPolicy": {"Name": "no"},
        },
    });
    if let Some(req) = requested {
        if let Some(env) = req.get("Env").filter(|v| v.is_array()) {
            body["Env"] = env.clone();
        }
        let host = &req["HostConfig"];
        if let Some(mode) = host["NetworkMode"].as_str().filter(|m| !m.is_empty() && *m != "default") {
            body["HostConfig"]["NetworkMode"] = json!(mode);
        }
        for key in ["Dns", "DnsSearch", "DnsOptions", "ExtraHosts"] {
            if let Some(val) = host.get(key).filter(|v| v.is_array()) {
                body["HostConfig"][key] = val.clone();
            }
        }
    }
    body
}

fn create_request_from_spec(spec: &super::engine::Spec) -> Value {
    let mut host = serde_json::Map::new();
    if !spec.network_mode.is_empty() && spec.network_mode != "default" {
        host.insert("NetworkMode".into(), json!(spec.network_mode));
    }
    if !spec.dns.is_empty() {
        host.insert("Dns".into(), json!(spec.dns));
    }
    if !spec.dns_search.is_empty() {
        host.insert("DnsSearch".into(), json!(spec.dns_search));
    }
    if !spec.dns_options.is_empty() {
        host.insert("DnsOptions".into(), json!(spec.dns_options));
    }
    if !spec.extra_hosts.is_empty() {
        let extra: Vec<String> = spec
            .extra_hosts
            .iter()
            .filter_map(|line| line.split_once('\t').map(|(ip, name)| format!("{name}:{ip}")))
            .collect();
        if !extra.is_empty() {
            host.insert("ExtraHosts".into(), json!(extra));
        }
    }
    let mut req = json!({ "HostConfig": host });
    if !spec.env.is_empty() {
        req["Env"] = json!(spec.env);
    }
    req
}

/// Replaces an unusable builder container. When the old container was Asagiri's
/// genuine pinned builder (e.g. migrating from VZ/Rosetta to HVF after hiding
/// `buildkit-qemu-x86_64`), preserves its buildx network/env/DNS options (Kiri-209);
/// an unpinned container is replaced cleanly with defaults.
fn replace_builder(engine: &Engine, old_id: &str, say: &mut dyn FnMut(&str)) -> Result<String, Error> {
    let saved = container_is_pinned(engine, old_id)
        .then(|| engine.with(old_id, |c| create_request_from_spec(&c.spec)).ok())
        .flatten();
    let _ = engine.remove(old_id, true, false);
    create_with(engine, saved.as_ref(), say)
}

fn create(engine: &Engine, say: &mut dyn FnMut(&str)) -> Result<String, Error> {
    create_with(engine, None, say)
}

fn create_with(engine: &Engine, requested: Option<&Value>, say: &mut dyn FnMut(&str)) -> Result<String, Error> {
    ensure_image(engine, say)?;
    let name = container_name();
    let req = Request::internal("POST", "/containers/create", &[("name", &name)], create_body_from(requested).to_string().into_bytes());
    let made = api::create_service(&req, engine)?;
    let id = made["Id"].as_str().unwrap_or_default().to_owned();
    if !container_is_pinned(engine, &id) {
        let _ = engine.remove(&id, true, false);
        return Err(Error::Conflict(format!("builder container {name} did not resolve to pinned {IMAGE}")));
    }
    crate::diag::info!("builder created", name = name);
    // Before its first start, whoever starts it (buildx, for one).
    write_config(engine, &id)?;
    Ok(id)
}

/// For a start of a container that is not Asagiri's builder: when it is the
/// stopped BuildKit container of another buildx builder
/// ([`other_builder_to_start`]), its amd64 emulator is hidden before buildkitd
/// starts and picks its platforms, as [`write_config`] does for Asagiri's own.
fn hide_other_builders_qemu(engine: &Engine, key: &str) {
    let ours = container_name();
    if let Ok(Some(id)) = engine.with(key, |c| other_builder_to_start(&c.name, c.status == Status::Running, &ours).then(|| c.id.clone()))
        && asagiri_vmm::rosetta_installed()
    {
        hide_amd64_qemu(engine, &id);
    }
}

/// `POST /containers/<builder>/start` from buildx (its docker-container
/// driver starts the container itself): the config is written first, as
/// for the daemon's own starts, so the mirror address and the cache limit
/// are today's, not whatever the container was made with (an older Asagiri's
/// mirror address, a bridge gateway that has since moved). A builder not made
/// from [`PINNED_CONFIGS`] is replaced with one that is before it starts.
/// A stopped BuildKit container from another buildx builder (`docker buildx
/// create --driver docker-container`, Kamal's) gets its amd64 emulator hidden
/// first, as Asagiri's own does ([`hide_other_builders_qemu`]).
pub fn start(engine: &Engine, key: &str) -> Result<(), Error> {
    start_with_trust(engine, key, &TRUST_PENDING)
}

pub(super) fn start_with_trust(engine: &Engine, key: &str, pending: &std::sync::atomic::AtomicBool) -> Result<(), Error> {
    let Some((id, status)) = find(engine) else {
        hide_other_builders_qemu(engine, key);
        return engine.start(key);
    };
    // Use the engine's aliases and name precedence, including short unique IDs.
    if engine.resolve(key)? != id {
        hide_other_builders_qemu(engine, key);
        return engine.start(key);
    }
    // Before the lock: a pull must not hold the builder up for others.
    if status != Status::Running && !container_is_pinned(engine, &id) {
        ensure_image(engine, &mut |_| {})?;
    }
    let _g = ENSURE.lock().unwrap_or_else(|e| e.into_inner());
    // Re-read under ENSURE: engine.start returns Ok for an already-running
    // container, which does not prove it loaded the installed trust policy.
    if engine.with(&id, |c| c.status == Status::Running)? {
        if pending.load(Ordering::Acquire) {
            return Err(Error::Conflict("builder trust policy is pending; an already-running builder must be restarted before admission".into()));
        }
        return Ok(());
    }
    let id = if builder_usable(engine, &id) {
        id
    } else {
        crate::diag::warn!("replacing builder container before start", id = &id[..id.len().min(12)]);
        replace_builder(engine, &id, &mut |_| {})?
    };
    write_config(engine, &id)?;
    engine.start(&id)?;
    LAST_USE.store(now_secs(), Ordering::Relaxed);
    pending.store(false, Ordering::Release);
    Ok(())
}

/// `POST /containers/<builder>/exec`, before the exec is registered: a
/// running builder whose registry tables are not today's, with nothing
/// using it, or one still pending a trust policy, is restarted first, so the
/// `buildctl dial-stdio` a build buildx starts reaches each registry as a pull
/// does (upstream Kiri does this at exec create too). Not at exec start: a
/// stop or start drops the container's unstarted execs, as Docker does, so
/// restarting there removed the very exec being started and the client got
/// 404 "No such exec instance" for its upgrade ("unable to upgrade to tcp,
/// received 404"). A builder that is not running is left alone: the create
/// answers as for any stopped container.
pub fn before_exec_create(engine: &Engine, key: &str) -> Result<(), Error> {
    let Some((id, _)) = find(engine) else { return Ok(()) };
    if engine.resolve(key).ok().as_deref() != Some(id.as_str()) { return Ok(()); }
    let _g = ENSURE.lock().unwrap_or_else(|e| e.into_inner());
    // Re-checked under ENSURE: another exec, a build or the idle watch may
    // have refreshed, stopped or started using the builder meanwhile.
    let Some((_, status)) = find(engine).filter(|(found, _)| *found == id) else { return Ok(()) };
    let up = status == Status::Running;
    if restart_before_exec_create(TRUST_PENDING.load(Ordering::Acquire), up, builder_busy(engine, &id), up && stale_now(engine)) {
        ensure_running_locked(engine, &mut |_| {}, 0)?;
    }
    Ok(())
}

/// Whether [`before_exec_create`] restarts the builder: only a running one,
/// for a pending trust policy (which [`ensure_running_locked`] refuses while
/// anything uses the builder) or for stale tables with nothing using it.
fn restart_before_exec_create(trust_pending: bool, up: bool, busy: bool, stale: bool) -> bool {
    up && (trust_pending || restart_now(up, busy, stale))
}

/// Whether exec start admission restarts the builder: only for a trust
/// policy still pending, never for stale registry tables, which
/// [`before_exec_create`] handles before the exec exists.
fn restart_at_exec_start(trust_pending: bool) -> bool {
    trust_pending
}

/// Buildx's docker-container driver uses exec/dial-stdio rather than /grpc.
/// Keep ENSURE until exec_start registers the process, so a CA update cannot
/// slip between trust admission and the active-exec check.
pub fn before_exec(engine: &Engine, exec: &str) -> Result<Option<std::sync::MutexGuard<'static, ()>>, Error> {
    let container = engine.with_exec(exec, |e| e.container_id.clone())?;
    if find(engine).is_none_or(|(id, _)| id != container) { return Ok(None); }
    let guard = ENSURE.lock().unwrap_or_else(|e| e.into_inner());
    if find(engine).is_none_or(|(id, _)| id != container) {
        return Err(Error::Conflict("builder changed before exec admission".into()));
    }
    if restart_at_exec_start(TRUST_PENDING.load(Ordering::Acquire)) {
        ensure_running_locked(engine, &mut |_| {}, 0)?;
    }
    Ok(Some(guard))
}

/// Whether the builder container runs on the host network (`--driver-opt
/// network=host`), which reaches the mirror at a different address.
fn builder_host_net(engine: &Engine, id: &str) -> bool {
    engine.with(id, |c| c.spec.network_mode == "host").unwrap_or(false)
}

/// buildkitd.toml as the builder's config last had it, so a registry pulled
/// from inside a listed network, a new registry pulled from, a bridge gateway
/// that moved, a switch to the host network, or a new build cache limit
/// reaches a running builder at the next build. `None` until this daemon has
/// written the file: a builder found running then (left from before the
/// daemon started) may have anything, and is treated as stale.
static WRITTEN: Mutex<Option<String>> = Mutex::new(None);

/// Whether a running builder's config is not today's.
fn is_stale(written: Option<&str>, current: &str) -> bool {
    written.is_none_or(|w| w != current)
}

/// The garbage collector's limits and the registries, for buildkitd's next
/// start. [`WRITTEN`] says so only once the file is in place.
fn write_config(engine: &Engine, id: &str) -> Result<(), Error> {
    let policy = super::registry_config::snapshot();
    let registries = super::mirror::config_for(engine, &policy, builder_host_net(engine, id));
    let config = config_toml(cache_limit(), &registries);
    let archive = config_archive(&config, &policy.settings);
    let written = copy_in(engine, id, "/etc", &mut io::Cursor::new(archive));
    *WRITTEN.lock().unwrap_or_else(|e| e.into_inner()) = written.is_ok().then_some(config);
    if let Err(e) = written {
        crate::diag::warn!("builder config not written", error = format!("{e:?}"));
        return Err(e);
    }
    if asagiri_vmm::rosetta_installed() {
        hide_amd64_qemu(engine, id);
    }
    Ok(())
}

fn config_archive(config: &str, settings: &asagiri_image::RegistrySettings) -> Vec<u8> {
    let files = settings.ca_certificates().values().map(|pem|
        (super::mirror::ca_path(pem).trim_start_matches("/etc/").to_owned(), pem.as_bytes())
    ).collect::<std::collections::BTreeMap<_, _>>();
    let mut entries = vec![("buildkit/", None), ("buildkit/buildkitd.toml", Some(config.as_bytes()))];
    entries.extend(files.iter().map(|(path, bytes)| (path.as_str(), Some(*bytes))));
    tar(&entries)
}

/// Serialize CA updates with build admission. A running build retains its
/// admitted policy; a trust change is rejected before persistence while busy.
pub fn set_registry_config(engine: &Engine, patch: &Value) -> Result<Value, Error> {
    let _g = ENSURE.lock().unwrap_or_else(|e| e.into_inner());
    let before = super::registry_config::snapshot();
    let after = before.patched(patch).map_err(Error::BadRequest)?;
    let trust_changed = before.settings.ca_certificates() != after.settings.ca_certificates();
    let builder = find(engine);
    let execs = builder.as_ref().map_or(0, |(id, _)| engine.running_execs(id));
    trust_update_admission(trust_changed, BUILDS.load(Ordering::Relaxed), execs)?;
    if trust_changed {
        if let Some((id, Status::Running)) = &builder {
            if engine.is_paused(id) { engine.pause(id, false)?; }
            engine.stop(id, Duration::from_secs(10))?;
            engine.wait(id, "not-running")?;
        }
        TRUST_PENDING.store(true, Ordering::Release);
    }
    let report = super::registry_config::set(patch).map_err(Error::BadRequest)?;
    if before != after || patch.get("registry-ca-certificates").is_some() {
        refresh_locked(engine)?;
    }
    Ok(report)
}

fn trust_update_admission(changed: bool, builds: usize, execs: usize) -> Result<(), Error> {
    if changed && (builds > 0 || execs > 0) {
        return Err(Error::Conflict("registry CA certificates cannot change while the builder is busy; retry after builds finish".into()));
    }
    Ok(())
}

/// Applies a changed setting that buildkitd reads from its config (the
/// registry mirrors): writes the file, and when the builder is running with
/// no build under way, stops it, so the next build starts it with the new
/// file. A build in flight keeps the old config until its next start, and
/// the builder is left stale for the next build or the idle watch.
pub fn refresh(engine: &Engine) -> Result<(), Error> {
    // The same lock making, starting and stopping the builder take: a build
    // cannot start while its config is being replaced.
    let _g = ENSURE.lock().unwrap_or_else(|e| e.into_inner());
    refresh_locked(engine)
}

fn refresh_locked(engine: &Engine) -> Result<(), Error> {
    let Some((id, status)) = find(engine) else { return Ok(()) };
    // What a running builder loaded: it keeps that until it stops.
    let loaded = WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    write_config(engine, &id)?;
    if status != Status::Running {
        return Ok(());
    }
    if builder_busy(engine, &id) {
        *WRITTEN.lock().unwrap_or_else(|e| e.into_inner()) = loaded;
        return Ok(());
    }
    if engine.is_paused(&id) {
        let _ = engine.pause(&id, false);
    }
    if let Err(e) = engine.stop(&id, Duration::from_secs(10)) {
        *WRITTEN.lock().unwrap_or_else(|e| e.into_inner()) = loaded;
        return Err(e);
    }
    Ok(())
}

/// Stops a running builder (resumed first, if Asagiri paused it), and only
/// then writes today's config, into a container nothing runs in: a builder
/// that would not stop keeps running with what [`WRITTEN`] says it has.
/// Returns `true` only once the builder has stopped and its config is written.
fn stop_then_write(engine: &Engine, id: &str) -> bool {
    stop_then_write_with(
        engine.is_paused(id),
        || engine.pause(id, false),
        || engine.stop(id, Duration::from_secs(10)).map(|_| ()),
        || write_config(engine, id).is_ok(),
    )
}

fn stop_then_write_with(
    paused: bool,
    resume: impl FnOnce() -> Result<(), Error>,
    stop: impl FnOnce() -> Result<(), Error>,
    write: impl FnOnce() -> bool,
) -> bool {
    let (mut resume, mut stop, mut write) = (Some(resume), Some(stop), Some(write));
    for step in STOP_THEN_WRITE {
        match step {
            Step::Resume if paused => {
                if let Err(e) = resume.take().unwrap()() {
                    crate::diag::warn!("builder not stopped after a settings change", error = format!("{e:?}"));
                    return false;
                }
            }
            Step::Resume => {}
            Step::Stop => {
                if let Err(e) = stop.take().unwrap()() {
                    crate::diag::warn!("builder not stopped after a settings change", error = format!("{e:?}"));
                    return false;
                }
            }
            Step::Write => return write.take().unwrap()(),
        }
    }
    true
}

/// The steps of [`stop_then_write`], in order.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Step {
    Resume,
    Stop,
    Write,
}
const STOP_THEN_WRITE: [Step; 3] = [Step::Resume, Step::Stop, Step::Write];

/// Whether the config the builder runs with is not today's: a registry in
/// a listed network or a new registry pulled from, a setting saved while a
/// build ran, the mirror's address moved, or the builder switched to or
/// from the host network, since it was written.
fn stale_now(engine: &Engine) -> bool {
    let host_net = find(engine).is_some_and(|(id, _)| builder_host_net(engine, &id));
    let current = config_toml(cache_limit(), &super::mirror::config_for(engine, &super::registry_config::snapshot(), host_net));
    is_stale(WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).as_deref(), &current)
}

/// Whether a builder is restarted with today's config now: only one that is
/// running (or paused idle), with nothing using it, and a config not today's.
fn restart_now(up: bool, busy: bool, stale: bool) -> bool {
    up && !busy && stale
}

/// From the idle watch: a builder whose config is not today's, and that
/// nothing uses, is stopped with today's config in place, so the next
/// build, buildx's own included, starts it with that. Skipped while the
/// builder is being made or started.
fn refresh_if_stale(engine: &Engine) {
    let _g = match ENSURE.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return,
    };
    let Some((id, status)) = find(engine) else { return };
    if restart_now(status == Status::Running, builder_busy(engine, &id), stale_now(engine)) {
        stop_then_write(engine, &id);
    }
}

/// A build through the daemon, or a `buildx` session executing in the
/// builder, is under way: stopping it now would cut that off.
fn builder_busy(engine: &Engine, id: &str) -> bool {
    BUILDS.load(Ordering::Relaxed) > 0 || engine.running_execs(id) > 0
}

/// BuildKit's x86-64 emulator, which it runs amd64 build steps under when it
/// thinks the machine can't run them itself.
const AMD64_QEMU: &str = "buildkit-qemu-x86_64";

/// With Rosetta shared into the VM, amd64 build steps run through Rosetta,
/// as `docker run --platform linux/amd64` does. BuildKit decides whether
/// amd64 runs natively by starting a tiny amd64 program in an empty chroot,
/// where Rosetta can't start (it needs `/proc/self/exe`), so it would run
/// every amd64 step under its own QEMU instead: much slower, and some
/// programs crash there (Bun aborts with "MemoryExhaustion"). With no
/// executable emulator BuildKit runs the step directly, and the kernel
/// hands it to Rosetta, which works inside the step's container. Other
/// platforms (arm/v7, riscv64…) keep their emulators. An empty file, not
/// executable, takes the emulator's place, so builders made before this
/// change get it too, and so do the BuildKit containers of builders the
/// user (or a tool) made with buildx ([`other_builder_to_start`]).
fn hide_amd64_qemu(engine: &Engine, id: &str) {
    let archive = tar(&[(AMD64_QEMU, Some(&[]))]);
    if let Err(e) = copy_in(engine, id, "/usr/bin", &mut io::Cursor::new(archive)) {
        crate::diag::warn!("builder amd64 emulator not hidden", error = format!("{e:?}"));
    }
}

/// Whether a container about to start is the BuildKit daemon of a buildx
/// builder other than Asagiri's own (buildx names it
/// `buildx_buildkit_<builder><n>`), still stopped, so its amd64 emulator is
/// hidden before buildkitd starts and picks its platforms. Asagiri's own
/// builder gets that from [`write_config`].
fn other_builder_to_start(name: &str, running: bool, ours: &str) -> bool {
    !running && name != ours && name.starts_with("buildx_buildkit_")
}

/// `POST /containers/create` for the builder's name, from buildx when it
/// first builds (its docker-container driver makes the container itself):
/// the daemon makes its own instead, as buildx would but without a restart
/// policy and with today's config, and buildx then starts and uses it.
/// Only a build makes it: buildx looking the container up (`docker buildx
/// ls`, `inspect`, the window's Builds view) makes and pulls nothing, so a
/// fresh Asagiri has no builder, image or cache volume until the first build.
/// None for any other name, or when the builder exists (the usual 409).
pub fn create_for_buildx(engine: &Engine, req: &Request) -> Option<Result<Value, Error>> {
    if req.query("name").map(|n| n.trim_start_matches('/')) != Some(container_name().as_str()) {
        return None;
    }
    let requested = if req.body.is_empty() {
        None
    } else {
        match serde_json::from_slice::<Value>(&req.body) {
            Ok(v) => Some(v),
            Err(e) => return Some(Err(Error::BadRequest(format!("invalid JSON: {e}")))),
        }
    };
    // The managed container has its own defaults, but its special name must
    // not silently accept isolation settings the ordinary create rejects.
    if let Some(body) = &requested
        && let Err(error) = api::validate_isolation(&body["HostConfig"])
    {
        return Some(Err(error));
    }
    let _g = ENSURE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((id, _)) = find(engine) {
        if container_is_pinned(engine, &id) {
            return None;
        }
        if builder_busy(engine, &id) {
            return Some(Err(Error::Conflict("Asagiri's builder runs an unpinned image and is in use; it is replaced when its builds finish".into())));
        }
        let _ = engine.remove(&id, true, false);
    }
    Some(create_with(engine, requested.as_ref(), &mut |_| {}).map(|id| json!({"Id": id, "Warnings": []})))
}

/// The builder, made if need be, started and answering. `say` hears what
/// takes a while (a pull, a start). The caller holds one [`Busy`]. A builder
/// not made from [`PINNED_CONFIGS`] is replaced.
fn ensure_running(engine: &Engine, say: &mut dyn FnMut(&str)) -> Result<String, Error> {
    if find(engine).is_none_or(|(id, _)| !container_is_pinned(engine, &id)) {
        // Before the lock: a pull must not hold the builder up for others.
        ensure_image(engine, say)?;
    }
    let _g = ENSURE.lock().unwrap_or_else(|e| e.into_inner());
    ensure_running_locked(engine, say, 1)
}

/// Under [`ENSURE`]. `held` is how many of [`BUILDS`] are the caller's own.
fn ensure_running_locked(engine: &Engine, say: &mut dyn FnMut(&str), held: usize) -> Result<String, Error> {
    let (id, status) = match find(engine) {
        Some((id, status)) if builder_usable(engine, &id) => (id, status),
        // Replaced only between builds, as a stale config is: removing it
        // now would cut off a build or a buildx session using it.
        Some((old_id, _)) if BUILDS.load(Ordering::Relaxed) > held || engine.running_execs(&old_id) > 0 => {
            return Err(Error::Conflict("Asagiri's builder has to be replaced and is in use; it is replaced when its builds finish".into()));
        }
        Some((old_id, _)) => {
            crate::diag::warn!("replacing builder container", id = &old_id[..old_id.len().min(12)]);
            (replace_builder(engine, &old_id, say)?, Status::Created)
        }
        None => (create(engine, say)?, Status::Created),
    };
    let mut running = status == Status::Running;
    // A registry in a listed network pulled from, or a setting saved while
    // the builder ran: restarted with the new file while no other build
    // uses it, as buildkitd reads it only when it starts.
    let others = BUILDS.load(Ordering::Relaxed) > held || engine.running_execs(&id) > 0;
    if running && restart_now(true, others, stale_now(engine)) {
        if engine.is_paused(&id) { engine.pause(&id, false)?; }
        engine.stop(&id, Duration::from_secs(10))?;
        engine.wait(&id, "not-running")?;
        running = false;
    }
    prepare_trust(&TRUST_PENDING, running, engine.running_execs(&id), || {
        if engine.is_paused(&id) { engine.pause(&id, false)?; }
        engine.stop(&id, Duration::from_secs(10))?;
        engine.wait(&id, "not-running")?;
        Ok(())
    }, || {
        write_config(engine, &id)?;
        say("Starting Asagiri's builder (BuildKit)");
        engine.start(&id)
    })?;
    if engine.is_paused(&id) { engine.pause(&id, false)?; }
    LAST_USE.store(now_secs(), Ordering::Relaxed);
    wait_ready(engine, &id)?;
    Ok(id)
}

/// Waits for a started builder's buildkitd to answer.
fn wait_ready(engine: &Engine, id: &str) -> Result<(), Error> {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Ok((0, _)) = engine.exec_capture(id, &["buildctl", "debug", "workers"]) {
            return Ok(());
        }
        if find(engine).is_none_or(|(_, s)| s != Status::Running) || Instant::now() > deadline {
            let text: Vec<u8> = engine.logs(id, false).ok().flatten().map(|l| l.past.tail(Some(5)).flat_map(|r| r.data).collect()).unwrap_or_default();
            let text = String::from_utf8_lossy(&text);
            let tail: Vec<&str> = text.lines().collect();
            return Err(Error::Io(io::Error::other(format!("Asagiri's builder (BuildKit) did not start: {}", tail.join(" / ")))));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The pending bit is cleared only after installation and start succeed.
/// ENSURE excludes trust updates and other admissions across these callbacks.
fn prepare_trust(pending: &std::sync::atomic::AtomicBool, mut running: bool, execs: usize,
    stop: impl FnOnce() -> Result<(), Error>, start: impl FnOnce() -> Result<(), Error>) -> Result<(), Error> {
    if pending.load(Ordering::Acquire) && running {
        if execs > 0 { return Err(Error::Conflict("builder trust policy is pending while an external build is active".into())); }
        stop()?;
        running = false;
    }
    if !running { start()?; }
    pending.store(false, Ordering::Release);
    Ok(())
}

/// Excludes build admission while an idle watch changes backend power state.
/// Busy is acquired before admission, so a new build either prevents this
/// guard or waits in ensure_running and resumes the backend afterwards.
pub(super) fn idle_guard() -> Option<std::sync::MutexGuard<'static, ()>> {
    let guard = ENSURE.lock().unwrap_or_else(|e| e.into_inner());
    (BUILDS.load(Ordering::Relaxed) == 0).then_some(guard)
}

/// Pauses the builder once it has been idle [`idle_secs`]: no build here,
/// no exec in it (buildx's dial-stdio while it builds). Never wakes the VM.
pub fn watch(engine: Arc<Engine>) {
    super::mirror::start(&engine);
    let me = Arc::downgrade(&engine);
    drop(engine);
    let _ = std::thread::Builder::new().name("asa-builder-idl".into()).spawn(move || loop {
        std::thread::sleep(Duration::from_secs(15));
        let Some(engine) = me.upgrade() else { return };
        let idle = idle_secs();
        let Some((id, Status::Running)) = find(&engine) else {
            LAST_USE.store(0, Ordering::Relaxed);
            continue;
        };
        // A registry in a listed network pulled from, or a setting saved
        // while a build ran: the builder is put on
        // today's config as soon as nothing uses it, running or paused.
        if refresh_due(&engine, &id) {
            refresh_if_stale(&engine);
            LAST_USE.store(0, Ordering::Relaxed);
            continue;
        }
        // Paused already: once something resumes it, it gets a full idle
        // time again (counted from the first look at it running).
        if engine.is_paused(&id) {
            LAST_USE.store(0, Ordering::Relaxed);
            continue;
        }
        let now = now_secs();
        let busy = || BUILDS.load(Ordering::Relaxed) > 0 || engine.running_execs(&id) > 0;
        if idle == 0 || busy() || LAST_USE.load(Ordering::Relaxed) == 0 {
            LAST_USE.store(now, Ordering::Relaxed);
            continue;
        }
        if now.saturating_sub(LAST_USE.load(Ordering::Relaxed)) < idle {
            continue;
        }
        let Some(_g) = idle_guard() else { continue };
        // A build may have finished while admission was locked. Give that
        // completed build its full idle interval too.
        if busy() || now_secs().saturating_sub(LAST_USE.load(Ordering::Relaxed)) < idle {
            continue;
        }
        crate::diag::info!("builder idle, pausing it", secs = idle);
        if let Err(e) = engine.pause_idle_builder(&id) {
            crate::diag::warn!("builder did not pause", error = format!("{e:?}"));
        }
        LAST_USE.store(0, Ordering::Relaxed);
    });
}

/// Whether the idle watch restarts the builder for its config now.
fn refresh_due(engine: &Engine, id: &str) -> bool {
    restart_now(true, builder_busy(engine, id), stale_now(engine))
}

/// A build in progress, for the idle watch.
pub(super) struct Busy;

impl Busy {
    pub(super) fn new() -> Busy {
        BUILDS.fetch_add(1, Ordering::Relaxed);
        Busy
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        LAST_USE.store(now_secs(), Ordering::Relaxed);
        BUILDS.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Docker's built-in driver and the existing docker-container builder share
/// one backend and cache. Old backends need the new private socket mount;
/// replace only their disposable record, and only between builds.
pub(super) fn connection(engine: &Engine) -> Result<(asagiri_vmm::VsockStream, Busy), Error> {
    {
        let _g = ENSURE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((id, status)) = find(engine) {
            let current = engine.with(&id, |c| c.spec.engine_service && c.spec.mount_info.iter()
                .any(|m| m["Destination"] == "/run/buildkit" && m["Name"] == asagiri_proto::BUILDKIT_SOCKET_VOLUME))?;
            if !current {
                if BUILDS.load(Ordering::Relaxed) != 0 || engine.running_execs(&id) != 0 {
                    return Err(Error::Conflict("Finish the active build before upgrading the managed BuildKit connection".into()));
                }
                if status == Status::Running {
                    if engine.is_paused(&id) { engine.pause(&id, false)?; }
                    engine.stop(&id, Duration::from_secs(10))?;
                }
                // Both the cache and socket are named volumes, retained.
                engine.remove(&id, false, false)?;
            }
        }
    }
    let busy = Busy::new();
    ensure_running(engine, &mut |_| {})?;
    let stream = engine.vm()?.connect(asagiri_proto::BUILDKIT_PORT)?;
    Ok((stream, busy))
}

// --- In and out of the container -------------------------------------------

fn internal_exec(argv: &[String], stdin: bool, env: Vec<String>) -> ExecConfig {
    ExecConfig { console_size: None, argv: argv.to_vec(), env, cwd: "/".into(), user: String::new(), tty: false, stdin, privileged: true, internal: true, caps: None, report: false }
}

/// A tar archive, as `docker cp` takes it, from (path, contents) entries; a
/// path ending in `/` with no contents is a directory.
fn tar(entries: &[(&str, Option<&[u8]>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, data) in entries {
        let mut h = [0u8; 512];
        let field = |h: &mut [u8; 512], at: usize, len: usize, v: &[u8]| h[at..at + v.len().min(len)].copy_from_slice(&v[..v.len().min(len)]);
        field(&mut h, 0, 100, name.as_bytes());
        let size = data.map_or(0, <[u8]>::len);
        field(&mut h, 100, 8, if data.is_some() { b"0000644\0" } else { b"0000755\0" });
        field(&mut h, 108, 8, b"0000000\0");
        field(&mut h, 116, 8, b"0000000\0");
        field(&mut h, 124, 12, format!("{size:011o}\0").as_bytes());
        field(&mut h, 136, 12, format!("{:011o}\0", now_secs()).as_bytes());
        field(&mut h, 148, 8, b"        ");
        h[156] = if data.is_some() { b'0' } else { b'5' };
        field(&mut h, 257, 8, b"ustar\x0000");
        let sum: u32 = h.iter().map(|b| u32::from(*b)).sum();
        field(&mut h, 148, 8, format!("{sum:06o}\0 ").as_bytes());
        out.extend_from_slice(&h);
        if let Some(d) = data {
            out.extend_from_slice(d);
            out.resize(out.len().div_ceil(512) * 512, 0);
        }
    }
    out.resize(out.len() + 1024, 0);
    out
}

/// Unpacks a tar archive into a directory of the container, as `docker cp` does.
fn copy_in(engine: &Engine, id: &str, path: &str, archive: &mut dyn Read) -> Result<(), Error> {
    let stream = engine.copy(id, asagiri_proto::copy_op::IN, path, asagiri_proto::copy_flags::CHUNKED)?;
    let mut to_guest = stream.try_clone_file()?;
    api::send_chunks(archive, &mut to_guest)?;
    let mut from_guest = stream.try_clone_file()?;
    let frame = api::guest_frame(&mut from_guest)?;
    match asagiri_proto::decode(&frame) {
        Ok(asagiri_proto::Msg::CopyDone) => Ok(()),
        Ok(asagiri_proto::Msg::Error(m)) => Err(api::copy_error(m)),
        Ok(other) => Err(Error::Io(io::Error::other(format!("unexpected copy reply: {other:?}")))),
        Err(e) => Err(Error::Io(io::Error::other(format!("bad copy reply: {e:?}")))),
    }
}

/// Runs a command in the container with `input` as its stdin; returns its
/// exit code and output.
fn exec_with_input(engine: &Engine, id: &str, argv: &[String], input: &mut dyn Read) -> Result<(i32, String), Error> {
    let exec = engine.exec_create(id, internal_exec(argv, true, Vec::new()))?;
    let (_, rx) = match engine.exec_start(&exec) {
        Ok(v) => v,
        Err(e) => {
            engine.forget_exec(&exec);
            return Err(e);
        }
    };
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match input.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if engine.input(&exec, &buf[..n]).is_err() {
                    break;
                }
            }
        }
    }
    let _ = engine.close_stdin(&exec);
    let out: Vec<u8> = rx.into_iter().flat_map(|(_, d)| d).collect();
    let code = engine.with_exec(&exec, |e| e.exit_code.unwrap_or(-1)).unwrap_or(-1);
    engine.forget_exec(&exec);
    Ok((code, String::from_utf8_lossy(&out).into_owned()))
}

fn run_ok(engine: &Engine, id: &str, argv: &[&str]) -> Result<(), String> {
    match engine.exec_capture(id, argv) {
        Ok((0, _)) => Ok(()),
        Ok((code, out)) => Err(format!("{} failed ({code}): {}", argv.join(" "), out.trim())),
        Err(e) => Err(format!("{e:?}")),
    }
}

// --- POST /build -----------------------------------------------------------

/// What `POST /build` asks for, from its query.
#[derive(Debug, Default, PartialEq)]
struct Options {
    tags: Vec<String>,
    /// The Dockerfile's path in the context (or the remote).
    dockerfile: String,
    remote: Option<String>,
    target: String,
    build_args: Vec<(String, String)>,
    labels: Vec<(String, String)>,
    no_cache: bool,
    pull: bool,
    platform: String,
    /// `host` or `none`; empty for the default network.
    network: String,
    /// `name=ip`, as BuildKit's frontend takes them.
    extra_hosts: Vec<String>,
    shm_size: u64,
    ulimits: Vec<String>,
    cache_from: Vec<String>,
    quiet: bool,
    /// `buildid`, which `POST /build/cancel?id=` names.
    build_id: String,
}

fn json_query(req: &Request, key: &str) -> Result<Value, Error> {
    match req.query(key).filter(|v| !v.is_empty()) {
        None => Ok(Value::Null),
        Some(v) => serde_json::from_str(v).map_err(|e| Error::BadRequest(format!("invalid {key}: {e}"))),
    }
}

/// `a/b/Dockerfile` stays; a leading `./` or `/` goes; `..` is refused.
fn clean_path(p: &str) -> Result<String, Error> {
    match clean_path_bytes(p.as_bytes()) {
        Some(clean) => Ok(String::from_utf8(clean).expect("whole parts of UTF-8 text joined by '/' are UTF-8")),
        None => Err(Error::BadRequest(format!("the Dockerfile ({p}) must be within the build context"))),
    }
}

fn parse_extra_host(h: &str) -> Result<String, Error> {
    // `sep` is at a `:` or `=`: a char boundary.
    let Some(sep) = extra_host_name_end(h.as_bytes()) else {
        return Err(Error::BadRequest(format!("invalid extra host {h}")));
    };
    let (name, ip) = (&h[..sep], &h[sep + 1..]);
    if ip != "host-gateway" && ip.parse::<std::net::IpAddr>().is_err() {
        return Err(Error::BadRequest(format!("invalid extra host {h}")));
    }
    let ip = if ip == "host-gateway" { super::ports::HOST_ADDR } else { ip };
    Ok(format!("{name}={ip}"))
}

impl Options {
    fn parse(req: &Request) -> Result<Options, Error> {
        if req.query("version") == Some("2") {
            return Err(Error::BadRequest(
                "Asagiri builds with the classic builder API (version 1): BuildKit sessions go to Asagiri's builder through buildx (docker buildx use asagiri-build)".into(),
            ));
        }
        let mut tags = Vec::new();
        for t in req.queries("t").filter(|t| !t.is_empty()) {
            let r = Reference::parse(t).map_err(|_| Error::BadRequest(format!("invalid reference format: {t}")))?;
            if r.is_digest() {
                return Err(Error::BadRequest(format!("invalid reference format: {t}: a tag, not a digest")));
            }
            tags.push(r.short());
        }
        let pairs = |v: Value| -> Vec<(String, String)> {
            let mut out: Vec<(String, String)> = v.as_object().into_iter().flatten().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned()))).collect();
            out.sort();
            out
        };
        let network = match req.query("networkmode").unwrap_or_default() {
            "" | "default" | "bridge" => String::new(),
            m @ ("host" | "none") => m.to_owned(),
            m => return Err(Error::BadRequest(format!("network mode \"{m}\" not supported by buildkit"))),
        };
        let mut extra_hosts = Vec::new();
        for raw in req.queries("extrahosts").filter(|h| !h.is_empty()) {
            if raw.bytes().any(|b| b.is_ascii_control()) {
                return Err(Error::BadRequest(format!("invalid extra host {raw}")));
            }
            for h in raw.split(',').map(|s| s.trim_matches(' ')) {
                extra_hosts.push(parse_extra_host(h)?);
            }
        }
        let ulimits = json_query(req, "ulimits")?
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|u| Some(format!("{}={}:{}", u["Name"].as_str()?, u["Soft"].as_i64()?, u["Hard"].as_i64()?)))
            .collect();
        let cache_from = json_query(req, "cachefrom")?.as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_owned)).filter(|c| !c.is_empty()).collect();
        let dockerfile = clean_path(req.query("dockerfile").filter(|d| !d.is_empty()).unwrap_or("Dockerfile"))?;
        Ok(Options {
            tags,
            dockerfile: if dockerfile.is_empty() { "Dockerfile".into() } else { dockerfile },
            remote: req.query("remote").filter(|r| !r.is_empty()).map(str::to_owned),
            target: req.query("target").unwrap_or_default().to_owned(),
            build_args: pairs(json_query(req, "buildargs")?),
            labels: pairs(json_query(req, "labels")?),
            no_cache: req.flag("nocache"),
            pull: req.flag("pull"),
            platform: req.query("platform").unwrap_or_default().to_lowercase(),
            network,
            extra_hosts,
            shm_size: req.query("shmsize").and_then(|s| s.parse().ok()).unwrap_or(0),
            ulimits,
            cache_from,
            quiet: req.flag("q"),
            build_id: req.query("buildid").unwrap_or_default().to_owned(),
        })
    }

    /// `buildctl build …` for a context unpacked at `dir/context`.
    fn argv(&self, dir: &str) -> Vec<String> {
        let mut a: Vec<String> = ["buildctl", "build", "--progress", "plain", "--frontend", "dockerfile.v0"].map(str::to_owned).to_vec();
        let mut opt = |s: String| {
            a.push("--opt".into());
            a.push(s);
        };
        match &self.remote {
            Some(url) => {
                opt(format!("context={url}"));
                opt(format!("filename={}", self.dockerfile));
            }
            None => opt(format!("filename={}", self.dockerfile.rsplit('/').next().unwrap_or(&self.dockerfile))),
        }
        if !self.target.is_empty() {
            opt(format!("target={}", self.target));
        }
        for (k, v) in &self.build_args {
            opt(format!("build-arg:{k}={v}"));
        }
        for (k, v) in &self.labels {
            opt(format!("label:{k}={v}"));
        }
        if self.pull {
            opt("image-resolve-mode=pull".into());
        }
        if !self.platform.is_empty() {
            opt(format!("platform={}", self.platform));
        }
        if !self.network.is_empty() {
            opt(format!("force-network-mode={}", self.network));
        }
        if !self.extra_hosts.is_empty() {
            opt(format!("add-hosts={}", self.extra_hosts.join(",")));
        }
        if self.shm_size > 0 {
            opt(format!("shm-size={}", self.shm_size));
        }
        if !self.ulimits.is_empty() {
            opt(format!("ulimit={}", self.ulimits.join(",")));
        }
        if self.remote.is_none() {
            let (sub, _) = self.dockerfile.rsplit_once('/').unwrap_or(("", ""));
            a.extend(["--local".into(), format!("context={dir}/context"), "--local".into()]);
            a.push(if sub.is_empty() { format!("dockerfile={dir}/context") } else { format!("dockerfile={dir}/context/{sub}") });
        }
        if self.network == "host" {
            a.extend(["--allow".into(), "network.host".into()]);
        }
        if self.no_cache {
            a.push("--no-cache".into());
        }
        for c in &self.cache_from {
            a.extend(["--import-cache".into(), format!("type=registry,ref={c}")]);
        }
        // Names this build in BuildKit's history, for parents.rs.
        a.extend(["--ref-file".into(), parents::ref_file(dir)]);
        // An image archive on stdout, which the daemon loads into Asagiri's
        // store; the names are quoted, the CSV way, since there may be several.
        a.push("--output".into());
        a.push(if self.tags.is_empty() { "type=docker,dest=-".into() } else { format!("type=docker,\"name={}\",dest=-", self.tags.join(",")) });
        a
    }
}

/// The CLI's `X-Registry-Config` (base64 JSON: server → {username,
/// password, identitytoken, …}) as a docker config.json for buildctl.
fn registry_config(header: &str) -> Option<Vec<u8>> {
    let raw = asagiri_image::b64::decode(header)?;
    let servers: std::collections::BTreeMap<String, asagiri_image::registry::LooseCredentials> = serde_json::from_slice(&raw).ok()?;
    let mut auths = serde_json::Map::new();
    for (server, asagiri_image::registry::LooseCredentials(c)) in servers {
        let mut e = serde_json::Map::new();
        if !c.password.is_empty() {
            e.insert("auth".into(), asagiri_image::b64::encode(format!("{}:{}", c.username, c.password).as_bytes()).into());
        } else if !c.auth.is_empty() {
            e.insert("auth".into(), c.auth.into());
        } else if !c.username.is_empty() && c.identity_token.is_empty() {
            e.insert("auth".into(), asagiri_image::b64::encode(format!("{}:", c.username).as_bytes()).into());
        }
        if !c.identity_token.is_empty() {
            e.insert("identitytoken".into(), c.identity_token.into());
        }
        if !e.is_empty() {
            auths.insert(server, Value::Object(e));
        }
    }
    (!auths.is_empty()).then(|| json!({"auths": auths}).to_string().into_bytes())
}

/// Docker's JSON progress lines, chunked to the client. A client that has
/// gone stops the writing, not the build's cleanup.
struct Out<'a> {
    w: &'a mut UnixStream,
    broken: bool,
}

impl Out<'_> {
    fn line(&mut self, v: Value) {
        if !self.broken && http::chunk(self.w, format!("{v}\r\n").as_bytes()).is_err() {
            self.broken = true;
        }
    }

    fn stream(&mut self, text: &str) {
        self.line(json!({"stream": text}));
    }
}

/// Reads what arrives on a channel, in order, until its senders are gone.
struct ChanReader {
    rx: mpsc::Receiver<Vec<u8>>,
    buf: Vec<u8>,
    at: usize,
}

impl Read for ChanReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.at == self.buf.len() {
            match self.rx.recv() {
                Ok(b) => (self.buf, self.at) = (b, 0),
                Err(_) => return Ok(0),
            }
        }
        let n = out.len().min(self.buf.len() - self.at);
        out[..n].copy_from_slice(&self.buf[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// What a context body is, from its first bytes.
#[derive(Debug, PartialEq)]
enum Context {
    Tar,
    /// tar's flag to read it: `-z`, `-j`, `-J`.
    Compressed(&'static str),
    Zstd,
    /// Not an archive: the Dockerfile itself (`docker build - < Dockerfile`
    /// from an SDK), as Docker takes it.
    Dockerfile,
}

/// Whether `head` begins a tar archive: an empty body, `ustar` magic, an
/// all-zero end-of-archive block, or a V7 header whose octal checksum matches.
fn tar_header(head: &[u8]) -> bool {
    if head.is_empty() || head.get(257..262) == Some(b"ustar") {
        return true;
    }
    if head.len() < 512 {
        return false;
    }
    if head[..512].iter().all(|&b| b == 0) {
        return true;
    }
    let Some(s) = std::str::from_utf8(&head[148..156]).ok().map(|s| s.trim_matches([' ', '\0'])).filter(|s| !s.is_empty()) else {
        return false;
    };
    let Ok(want) = u32::from_str_radix(s, 8) else { return false };
    let unsigned = head[..148].iter().chain(&head[156..512]).map(|&b| u32::from(b)).sum::<u32>() + 8 * 32;
    let signed = head[..148].iter().chain(&head[156..512]).map(|&b| i32::from(b as i8)).sum::<i32>() + 8 * 32;
    want == unsigned || i32::try_from(want).ok() == Some(signed)
}

fn sniff(head: &[u8]) -> Context {
    match head {
        [0x1f, 0x8b, ..] => Context::Compressed("-z"),
        [b'B', b'Z', b'h', ..] => Context::Compressed("-j"),
        [0xfd, b'7', b'z', b'X', b'Z', 0, ..] => Context::Compressed("-J"),
        [0x28, 0xb5, 0x2f, 0xfd, ..] => Context::Zstd,
        h if tar_header(h) => Context::Tar,
        _ => Context::Dockerfile,
    }
}

/// The address `host-gateway` means in a build on the bridge network, the
/// same for `POST /build` and the docker driver's ListWorkers label: the
/// Windows host relay's on WSL 2 when it is up, else the host address the
/// mirror is reached at.
pub(super) fn host_gateway(engine: &Engine) -> String {
    gateway_choice(crate::hostrelay::wsl_host_active(), || super::mirror::host_addr(engine))
}

fn gateway_choice(wsl_relay: bool, host_addr: impl FnOnce() -> String) -> String {
    if wsl_relay { crate::hostrelay::WSL_HOST_ADDR_STR.to_owned() } else { host_addr() }
}

/// `POST /build`: the classic builder API, run in the managed BuildKit.
pub fn build(req: &Request, engine: &Arc<Engine>, w: &mut UnixStream, r: &mut BufReader<UnixStream>) -> io::Result<Next> {
    let mut o = match Options::parse(req) {
        Ok(o) => o,
        Err(e) => {
            api::error_with(w, e, "Connection: close\r\n")?;
            return Ok(Next::Close);
        }
    };
    // `host-gateway` was parsed as the Mac's address; on WSL 2 with the Windows
    // host relay active it's 192.168.65.254, and on a plain Linux host it's the
    // bridge gateway, or 127.0.0.1 for `--network host`, as `docker run` gives
    // (asagiri-init maps it there).
    let wsl_relay = crate::hostrelay::wsl_host_active();
    let host = if !wsl_relay && cfg!(target_os = "linux") && o.network == "host" {
        "127.0.0.1".to_owned()
    } else {
        gateway_choice(wsl_relay, || super::mirror::host_addr(engine))
    };
    if host != super::ports::HOST_ADDR {
        let mac = format!("={}", super::ports::HOST_ADDR);
        for h in o.extra_hosts.iter_mut().filter(|h| h.ends_with(&mac)) {
            *h = format!("{}={host}", &h[..h.len() - mac.len()]);
        }
    }
    let _busy = Busy::new();
    // The answer starts before the context is read: a client waiting on
    // `Expect: 100-continue` is told to send it first.
    if o.remote.is_none() {
        req.accept_body(w)?;
    }
    http::begin_stream_with(w, 200, "application/json", "Connection: close\r\n")?;
    let probe = w.try_clone()?;
    let began = Instant::now();
    let mut out = Out { w, broken: false };
    let result = run(req, engine, &mut o, r, &mut out, &probe);
    match result {
        Ok(images) => {
            engine.prune_layers();
            let id = images[0].config_digest.clone();
            // For the builder test data's runs: who built it (nativebuild.rs).
            let _ = super::nativebuild::record_path(&id, "fallback docker build (classic API)");
            let short: String = id.trim_start_matches("sha256:").chars().take(12).collect();
            out.line(json!({"aux": {"ID": id}}));
            if o.quiet {
                out.stream(&format!("{id}\n"));
            } else {
                out.stream(&format!("Successfully built {short}\n"));
            }
            for i in images.iter().filter(|i| !i.name.starts_with("sha256:")) {
                engine.emit_image("tag", &i.config_digest, &i.name);
                if !o.quiet {
                    out.stream(&format!("Successfully tagged {}\n", i.name));
                }
            }
            crate::diag::info!("image built", tags = o.tags.join(","), ms = began.elapsed().as_millis());
        }
        Err(m) => {
            crate::diag::warn!("build failed", error = m);
            out.line(json!({"errorDetail": {"message": m}, "error": m}));
        }
    }
    if !out.broken {
        http::end(out.w)?;
    }
    // The body may be partly unread after a failure.
    Ok(Next::Close)
}

fn run(req: &Request, engine: &Engine, o: &mut Options, r: &mut BufReader<UnixStream>, out: &mut Out<'_>, probe: &UnixStream) -> Result<Vec<asagiri_image::Image>, String> {
    let quiet = o.quiet;
    let id = ensure_running(engine, &mut |m| {
        if !quiet {
            out.stream(&format!("{m}\n"));
        }
    })
    .map_err(|e| match e {
        Error::NotFound(m) | Error::Conflict(m) | Error::BadRequest(m) | Error::Unauthorized(m) | Error::Forbidden(m) => m,
        Error::Io(e) => e.to_string(),
    })?;
    let dir = format!("{WORK}/{}", super::engine::random_hex(8));
    run_ok(engine, &id, &["mkdir", "-p", &format!("{dir}/context")])?;
    let built = (|| {
        let env = match req.header("X-Registry-Config").and_then(registry_config) {
            Some(config) => {
                copy_in(engine, &id, &dir, &mut io::Cursor::new(tar(&[("docker/", None), ("docker/config.json", Some(&config))]))).map_err(|e| format!("{e:?}"))?;
                vec![format!("DOCKER_CONFIG={dir}/docker")]
            }
            None => Vec::new(),
        };
        if o.remote.is_none() {
            send_context(engine, &id, &dir, req, r, o)?;
        }
        let images = buildctl(engine, &id, &dir, o, env, out, probe)?;
        parents::register(engine, &id, &dir, req, o, out, probe);
        Ok(images)
    })();
    let _ = engine.exec_capture(&id, &["rm", "-rf", &dir]);
    built
}

fn read_dockerfile(mut text: Vec<u8>, body: impl Read) -> Result<Vec<u8>, String> {
    let limit = (MAX_DOCKERFILE + 1).saturating_sub(text.len() as u64);
    body.take(limit).read_to_end(&mut text).map_err(|e| format!("reading the Dockerfile: {e}"))?;
    if text.len() as u64 > MAX_DOCKERFILE {
        return Err(format!("the Dockerfile exceeds {} MiB", MAX_DOCKERFILE >> 20));
    }
    Ok(text)
}

/// The request body, unpacked into `dir/context` in the builder.
fn send_context(engine: &Engine, id: &str, dir: &str, req: &Request, r: &mut BufReader<UnixStream>, o: &mut Options) -> Result<(), String> {
    let mut body = http::Body::new(req, r);
    let mut head = Vec::with_capacity(512);
    (&mut body).take(512).read_to_end(&mut head).map_err(|e| format!("reading the build context: {e}"))?;
    let ctx = format!("{dir}/context");
    match sniff(&head) {
        // Two zero blocks after the body end an archive whose last entry
        // isn't padded (Compose's classic builder sends those).
        Context::Tar => copy_in(engine, id, &ctx, &mut io::Cursor::new(head).chain(body).chain(io::repeat(0).take(1024))).map_err(|e| format!("unpacking the build context: {e:?}")),
        Context::Compressed(flag) => {
            let argv: Vec<String> = ["tar", "-x", flag, "-f", "-", "-C", &ctx].map(str::to_owned).to_vec();
            match exec_with_input(engine, id, &argv, &mut io::Cursor::new(head).chain(body)) {
                Ok((0, _)) => Ok(()),
                Ok((_, m)) => Err(format!("unpacking the build context: {}", m.trim())),
                Err(e) => Err(format!("unpacking the build context: {e:?}")),
            }
        }
        Context::Zstd => Err("a zstd-compressed build context isn't supported: send it as tar, gzip, bzip2 or xz".into()),
        Context::Dockerfile => {
            let text = read_dockerfile(head, body)?;
            o.dockerfile = "Dockerfile".into();
            copy_in(engine, id, &ctx, &mut io::Cursor::new(tar(&[("Dockerfile", Some(&text))]))).map_err(|e| format!("{e:?}"))
        }
    }
}

/// Runs the build: its progress (stderr) to the client as it comes, the
/// image archive (stdout) into Asagiri's store as it comes.
fn buildctl(engine: &Engine, id: &str, dir: &str, o: &Options, env: Vec<String>, out: &mut Out<'_>, probe: &UnixStream) -> Result<Vec<asagiri_image::Image>, String> {
    let argv = o.argv(dir);
    if !o.build_id.is_empty() {
        CANCELLABLE.lock().unwrap_or_else(|e| e.into_inner()).push((o.build_id.clone(), id.to_owned(), dir.to_owned()));
    }
    let built = buildctl_run(engine, id, dir, o, argv, env, out, probe);
    CANCELLABLE.lock().unwrap_or_else(|e| e.into_inner()).retain(|(_, _, d)| d != dir);
    built
}

/// `POST /build/cancel?id=`: interrupts that build (BuildKit cancels on SIGINT).
pub fn cancel(req: &Request, engine: &Engine) -> Result<Value, Error> {
    let id = req.query("id").unwrap_or_default();
    let found = CANCELLABLE.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(b, _, _)| !id.is_empty() && b == id).cloned();
    if let Some((_, container, dir)) = found {
        let _ = engine.exec_capture(&container, &["pkill", "-INT", "-f", &dir]);
    }
    Ok(Value::Null)
}

#[allow(clippy::too_many_arguments)]
fn buildctl_run(engine: &Engine, id: &str, dir: &str, o: &Options, argv: Vec<String>, env: Vec<String>, out: &mut Out<'_>, probe: &UnixStream) -> Result<Vec<asagiri_image::Image>, String> {
    let exec = engine.exec_create(id, internal_exec(&argv, false, env)).map_err(|e| format!("{e:?}"))?;
    let (_, rx) = match engine.exec_start(&exec) {
        Ok(v) => v,
        Err(e) => {
            engine.forget_exec(&exec);
            return Err(format!("{e:?}"));
        }
    };
    let mut cancelled = false;
    let mut tail: Vec<String> = Vec::new();
    let loaded = std::thread::scope(|s| {
        let (tx, lrx) = mpsc::sync_channel::<Vec<u8>>(64);
        let loader = s.spawn(move || asagiri_image::archive::load(&engine.store, ChanReader { rx: lrx, buf: Vec::new(), at: 0 }));
        let mut tx = Some(tx);
        let mut partial = Vec::new();
        loop {
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok((Stream::Stdout, data)) => {
                    // A loader that stopped (a bad archive) is reported below.
                    if tx.as_ref().is_some_and(|t| t.send(data).is_err()) {
                        tx = None;
                    }
                }
                Ok((Stream::Stderr, data)) => {
                    partial.extend_from_slice(&data);
                    while let Some(nl) = partial.iter().position(|b| *b == b'\n') {
                        let line = String::from_utf8_lossy(&partial[..=nl]).into_owned();
                        partial.drain(..=nl);
                        if !o.quiet {
                            out.stream(&line);
                        }
                        tail.push(line.trim_end().to_owned());
                        if tail.len() > 40 {
                            tail.remove(0);
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            // `docker build` interrupted: BuildKit cancels on SIGINT.
            if !cancelled && (out.broken || super::ops::gone(probe)) {
                cancelled = true;
                out.broken = true;
                let _ = engine.exec_capture(id, &["pkill", "-INT", "-f", dir]);
            }
        }
        if !partial.is_empty() {
            let line = String::from_utf8_lossy(&partial).into_owned();
            if !o.quiet {
                out.stream(&format!("{line}\n"));
            }
            tail.push(line);
        }
        drop(tx);
        loader.join().unwrap_or_else(|_| Err(io::Error::other("the image loader panicked")))
    });
    let code = engine.with_exec(&exec, |e| e.exit_code.unwrap_or(-1)).unwrap_or(-1);
    engine.forget_exec(&exec);
    if cancelled {
        return Err("build cancelled".into());
    }
    if code != 0 {
        return Err(failure(&tail, code));
    }
    match loaded {
        Ok(images) if !images.is_empty() => Ok(images),
        Ok(_) => Err("BuildKit sent no image".into()),
        Err(e) => Err(format!("loading the built image into Asagiri: {e}")),
    }
}

/// buildctl's own last word on a failed build (`error: failed to solve: …`).
fn failure(tail: &[String], code: i32) -> String {
    tail.iter()
        .rev()
        .find_map(|l| l.strip_prefix("error: ").or_else(|| l.strip_prefix("ERROR: ")))
        .map(str::to_owned)
        .or_else(|| tail.iter().rev().find(|l| !l.trim().is_empty()).cloned())
        .unwrap_or_else(|| format!("buildctl exited with code {code}"))
}

// --- Build cache -------------------------------------------------------------

enum OrphanPrune {
    Removed { vol: String, bytes: u64 },
    Skipped,
    BuilderPresent,
}

fn orphan_matches(v: &super::volumes::Volume, sel: &super::buildcache::Selection) -> bool {
    if sel.inuse || sel.parent || sel.shared {
        return false;
    }
    if sel.kind.as_deref().is_some_and(|k| k != "regular") {
        return false;
    }
    if sel.id.as_deref().is_some_and(|i| !v.name.contains(i)) {
        return false;
    }
    if sel.description.as_deref().is_some_and(|d| d != "buildkit cache volume") {
        return false;
    }
    if let Some(cut) = sel.cut {
        let created_secs = (v.created_ns as f64) / 1e9;
        if !super::ops::before(Some(cut), created_secs) {
            return false;
        }
    }
    true
}

fn prune_orphaned_volume(engine: &Engine, sel: &super::buildcache::Selection) -> Result<OrphanPrune, Error> {
    let vol = volume_name();
    if BUILDS.load(Ordering::Relaxed) > 0
        || !engine.volume_users(&vol).is_empty()
        || engine.volume_get(&vol).is_none_or(|v| !orphan_matches(&v, sel))
    {
        return Ok(OrphanPrune::Skipped);
    }
    let _g = ENSURE.lock().unwrap_or_else(|e| e.into_inner());
    if find(engine).is_some() {
        return Ok(OrphanPrune::BuilderPresent);
    }
    if BUILDS.load(Ordering::Relaxed) > 0 || !engine.volume_users(&vol).is_empty() {
        return Ok(OrphanPrune::Skipped);
    }
    let Some(v) = engine.volume_get(&vol) else {
        return Ok(OrphanPrune::Skipped);
    };
    if !orphan_matches(&v, sel) {
        return Ok(OrphanPrune::Skipped);
    }
    if let Some(why) = engine.refusal(&format!(
        "Volume {vol} was not removed, because the container list may be missing a container that uses it; `docker volume rm --force` removes it anyway"
    )) {
        return Err(Error::Conflict(why));
    }
    let cached = engine.volume_sizes_snapshot(Duration::ZERO).sizes.get(&vol).copied().unwrap_or(0);
    let live = if !engine.is_stopped() {
        let _awake = engine.hold_awake();
        // Only the reported size: a measurement too large to send falls
        // back to the cached one, as a missing one does.
        engine.vm().ok().and_then(|vm| vm.usage(Duration::from_secs(120)).ok().flatten())
    } else {
        None
    };
    let bytes = live
        .as_deref()
        .and_then(|lines| super::ops::parse_volume_usage(lines).get(&vol).copied())
        .unwrap_or(cached);
    match engine.volume_remove(&vol, false) {
        Ok(()) => Ok(OrphanPrune::Removed { vol, bytes }),
        Err(Error::NotFound(_)) => Ok(OrphanPrune::Skipped),
        Err(e) => Err(e),
    }
}

/// `POST /build/prune`: Asagiri's own builder's caches, then BuildKit's prune
/// if the builder exists (started for it if stopped), or safely removes an
/// orphaned builder cache volume when the builder container is absent and no
/// build is active.
/// `{CachesDeleted, SpaceReclaimed}`, of both.
pub fn prune(req: &Request, engine: &Engine) -> Result<Value, Error> {
    prune_with_native(req, engine, native_prune)
}

fn prune_with_native(
    req: &Request,
    engine: &Engine,
    prune_native: impl FnOnce(&Request, &Engine) -> Result<(Vec<String>, u64), Error>,
) -> Result<Value, Error> {
    // Docker's daemon puts this before every prune error.
    let f = prune_filters(req).map_err(|e| match e {
        Error::BadRequest(m) => Error::BadRequest(format!("failed to prune build cache: {m}")),
        e => e,
    })?;
    let argv = prune_argv(req, &f).map_err(|e| match e {
        Error::BadRequest(m) => Error::BadRequest(format!("failed to prune build cache: {m}")),
        e => e,
    })?;
    let sel = super::buildcache::Selection::of(req, &f).map_err(|e| match e {
        Error::BadRequest(m) => Error::BadRequest(format!("failed to prune build cache: {m}")),
        e => e,
    })?;
    let (mut ids, mut space) = prune_native(req, engine)?;
    let (_, blob_reclaimed) = engine.prune_blobs();
    space = space.saturating_add(blob_reclaimed);
    if find(engine).is_none() {
        match prune_orphaned_volume(engine, &sel)? {
            OrphanPrune::Removed { vol, bytes } => {
                ids.push(vol);
                space = space.saturating_add(bytes);
                if space > 0 {
                    engine.mark_disk_dirty();
                }
                return Ok(json!({"CachesDeleted": ids, "SpaceReclaimed": space}));
            }
            OrphanPrune::Skipped => {
                if space > 0 {
                    engine.mark_disk_dirty();
                }
                return Ok(json!({"CachesDeleted": ids, "SpaceReclaimed": space}));
            }
            OrphanPrune::BuilderPresent => {}
        }
    }
    let _busy = Busy::new();
    let id = ensure_running(engine, &mut |_| {})?;
    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    let (code, text) = engine.exec_capture(&id, &argv)?;
    if code != 0 {
        let last = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("buildctl prune failed");
        return Err(Error::Io(io::Error::other(last.trim_start_matches("error: ").to_owned())));
    }
    let vol = volume_name();
    engine.mark_volumes_dirty([&vol]);
    let (bk_ids, bk_space) = parse_prune(&text);
    ids.extend(bk_ids);
    space += bk_space;
    if space > 0 {
        engine.mark_disk_dirty();
    }
    Ok(json!({"CachesDeleted": ids, "SpaceReclaimed": space}))
}

/// The caches of Asagiri's own builder, as [`super::buildcache`] sees them.
fn native_caches<T>(engine: &Engine, f: impl FnOnce(&super::buildcache::Caches) -> T) -> Option<T> {
    let steps = super::buildcache::WorkerSteps { state_dir: super::state_dir().ok()? };
    // A Linux host's guest is a process of this machine: its cache folders
    // are on this disk. A VM's are not reachable from here.
    let mounts = cfg!(target_os = "linux").then(|| super::buildcache::Mounts { root: super::buildports::CACHE_ROOT.into(), gate: &super::buildports::cache_folders_in_use });
    Some(f(&super::buildcache::Caches { steps: &steps, store: &engine.store, mounts }))
}

/// Prunes Asagiri's own builder's caches as the request asks: (ids, bytes).
fn native_prune(req: &Request, engine: &Engine) -> Result<(Vec<String>, u64), Error> {
    let f = prune_filters(req)?;
    let sel = super::buildcache::Selection::of(req, &f)?;
    Ok(native_caches(engine, |c| super::buildcache::prune(c, &sel)).unwrap_or_default())
}

/// The `filters` of `/build/prune`, read as Docker's daemon reads them
/// (moby builder-next `Prune` and `toBuildkitPruneInfo`): `label` and
/// `label!` are accepted and ignored, since `docker system prune --filter
/// label=…` sends them here too; any other key takes one value, and `until`
/// with `unused-for` is refused.
fn prune_filters(req: &Request) -> Result<super::filters::Filters, Error> {
    const ONE: [&str; 9] = ["until", "unused-for", "id", "parent", "type", "description", "inuse", "shared", "private"];
    let f = api::filters(req, &[&ONE[..], &["label", "label!"]].concat())?;
    if f.values("until").is_some() && f.values("unused-for").is_some() {
        return Err(Error::BadRequest(r#"conflicting filters: "until" and "unused-for""#.into()));
    }
    for key in ONE {
        let mut v = f.values(key).unwrap_or_default().to_vec();
        v.sort();
        v.dedup();
        if v.len() > 1 {
            return Err(Error::BadRequest("filters expect only one value".into()));
        }
    }
    Ok(f)
}

fn prune_argv(req: &Request, f: &super::filters::Filters) -> Result<Vec<String>, Error> {
    let mut a: Vec<String> = ["buildctl", "prune", "--format", "{{json .}}"].map(str::to_owned).to_vec();
    if req.flag("all") {
        a.push("--all".into());
    }
    // Docker's sizes are bytes; buildctl's are MB (10^6).
    let mb = |key: &str| req.query(key).and_then(|v| v.parse::<u64>().ok()).filter(|v| *v > 0).map(|v| format!("{}", v as f64 / 1e6));
    for (key, flag) in [("keep-storage", "--keep-storage"), ("max-used-space", "--keep-storage"), ("reserved-space", "--keep-storage-min"), ("min-free-space", "--free-storage")] {
        if let Some(v) = mb(key)
            && !a.iter().any(|x| x == flag)
        {
            a.extend([flag.to_owned(), v]);
        }
    }
    // A duration, date or Unix time, as Docker takes it; BuildKit wants the
    // age, in whole seconds. A cut-off in the future keeps no age limit, as
    // Docker's negative duration does.
    for key in ["until", "unused-for"] {
        if let Some(cut) = super::ops::prune_until(f, key)? {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            if now > cut {
                a.extend(["--keep-duration".into(), format!("{}s", (now - cut).round().max(1.0) as u64)]);
            }
        }
    }
    for (key, as_) in [("id", "id~="), ("parent", "parents=="), ("type", "type=="), ("description", "description==")] {
        for v in f.values(key).into_iter().flatten() {
            a.extend(["--filter".into(), format!("{as_}{v}")]);
        }
    }
    for key in ["inuse", "shared", "private"] {
        if f.bool(key) == Ok(Some(true)) || f.values(key).is_some_and(|v| v.iter().any(String::is_empty)) {
            a.extend(["--filter".into(), key.to_owned()]);
        }
    }
    Ok(a)
}

/// `buildctl prune --format '{{json .}}'`: one record per line.
fn parse_prune(text: &str) -> (Vec<String>, u64) {
    let mut ids = Vec::new();
    let mut space = 0u64;
    for v in text.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        if let Some(id) = usage_field(&v, "id", "ID").as_str() {
            ids.push(id.to_owned());
            space = space.saturating_add(usage_field(&v, "size", "Size").as_u64().unwrap_or(0));
        }
    }
    (ids, space)
}

// Stored BuildKit images can predate the lower camel case UsageInfo JSON tags.
fn usage_field<'a>(record: &'a Value, current: &str, legacy: &str) -> &'a Value {
    record.get(current).unwrap_or(&record[legacy])
}

/// `system df`'s BuildCache: Asagiri's own builder's caches, and BuildKit's
/// records while the builder runs unpaused (asking a stopped one would start
/// it, and asking a paused one would unpause it via `exec_create`).
pub fn cache(engine: &Engine) -> Value {
    let mut rows = native_caches(engine, super::buildcache::rows).unwrap_or_default();
    let Some((id, Status::Running)) = find(engine) else { return Value::Array(rows) };
    if engine.is_paused(&id) {
        return Value::Array(rows);
    }
    let _busy = Busy::new();
    if let Ok((0, text)) = engine.exec_capture(&id, &["buildctl", "du", "--format", "{{json .}}"])
        && let Value::Array(bk) = du_rows(&text)
    {
        rows.extend(bk);
    }
    Value::Array(rows)
}

/// buildctl's usage records as Docker's BuildCache entries.
fn du_rows(text: &str) -> Value {
    let start = text.find('[').unwrap_or(text.len());
    let records: Vec<Value> = serde_json::Deserializer::from_str(&text[start..]).into_iter::<Vec<Value>>().next().and_then(Result::ok).unwrap_or_default();
    Value::Array(
        records
            .iter()
            .map(|r| {
                let parents = usage_field(r, "parents", "Parents");
                json!({
                    "ID": usage_field(r, "id", "ID"), "Parent": parents[0], "Parents": parents,
                    "Type": usage_field(r, "recordType", "RecordType"), "Description": usage_field(r, "description", "Description"),
                    "InUse": usage_field(r, "inUse", "InUse").as_bool().unwrap_or(false), "Shared": usage_field(r, "shared", "Shared").as_bool().unwrap_or(false),
                    "Size": usage_field(r, "size", "Size").as_i64().unwrap_or(0), "CreatedAt": usage_field(r, "createdAt", "CreatedAt"),
                    "LastUsedAt": usage_field(r, "lastUsedAt", "LastUsedAt"), "UsageCount": usage_field(r, "usageCount", "UsageCount").as_i64().unwrap_or(0),
                })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_gateway_label_uses_the_wsl_relay_address_like_post_build() {
        // The docker driver's ListWorkers label and POST /build share this
        // choice, so `--add-host x:host-gateway` agrees with `docker run`.
        assert_eq!(gateway_choice(true, || unreachable!("the relay wins on WSL 2")), "192.168.65.254");
        assert_eq!(gateway_choice(true, String::new), crate::hostrelay::WSL_HOST_ADDR_STR);
        assert_eq!(gateway_choice(false, || "172.17.0.1".into()), "172.17.0.1");
    }

    #[test]
    fn idle_power_changes_exclude_native_builds_and_new_admission() {
        let first = Busy::new();
        let second = Busy::new();
        assert!(idle_guard().is_none());
        drop(first);
        assert!(idle_guard().is_none());
        drop(second);
        let idle = idle_guard().expect("all native connections have closed");
        let (ready_tx, ready_rx) = mpsc::channel();
        let (admitted_tx, admitted_rx) = mpsc::channel();
        let connection = std::thread::spawn(move || {
            let _busy = Busy::new();
            ready_tx.send(()).unwrap();
            let _admission = ENSURE.lock().unwrap();
            admitted_tx.send(()).unwrap();
        });
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(admitted_rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        drop(idle);
        admitted_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        connection.join().unwrap();
        assert!(idle_guard().is_some());
    }

    /// A builder whose config this daemon never wrote, or whose registry
    /// tables are not today's, is stale.
    #[test]
    fn a_builder_whose_config_is_unknown_or_old_is_stale() {
        let none = "";
        let some = "[registry.\"registry.lan:5000\"]\n  http = true\n  insecure = true\n";
        assert!(is_stale(None, none), "never written by this daemon");
        assert!(is_stale(Some(none), some));
        assert!(!is_stale(Some(some), some));
        // A new build cache limit makes the written buildkitd.toml stale too.
        assert!(is_stale(Some(&config_toml(20 * GB, some)), &config_toml(8 * GB, some)), "changing cache_limit must mark builder stale");
    }

    #[test]
    fn create_for_buildx_preserves_host_network_and_dns_options() {
        let def = create_body_from(None);
        assert!(def["HostConfig"].get("NetworkMode").is_none());
        // Asagiri's own isolation and socket defaults stay.
        assert_eq!(def["HostConfig"]["CgroupParent"], "/docker/buildx");
        assert!(def["HostConfig"]["Mounts"].as_array().unwrap().iter().any(|m| m["Target"] == "/run/buildkit" && m["Source"] == asagiri_proto::BUILDKIT_SOCKET_VOLUME));

        let asked = json!({
            "Image": "moby/buildkit:buildx-stable-1",
            "Env": ["HTTP_PROXY=http://10.0.0.1:3128"],
            "HostConfig": {
                "NetworkMode": "host",
                "Dns": ["10.0.0.53"],
                "DnsSearch": ["corp.example"],
                "DnsOptions": ["ndots:2"],
                "ExtraHosts": ["reg.corp:10.0.0.9"],
                "RestartPolicy": {"Name": "always"},
            }
        });
        let merged = create_body_from(Some(&asked));
        assert_eq!(merged["HostConfig"]["NetworkMode"], "host");
        assert_eq!(merged["HostConfig"]["Dns"], json!(["10.0.0.53"]));
        assert_eq!(merged["HostConfig"]["DnsSearch"], json!(["corp.example"]));
        assert_eq!(merged["HostConfig"]["DnsOptions"], json!(["ndots:2"]));
        assert_eq!(merged["HostConfig"]["ExtraHosts"], json!(["reg.corp:10.0.0.9"]));
        assert_eq!(merged["Env"], json!(["HTTP_PROXY=http://10.0.0.1:3128"]));
        assert_eq!(merged["HostConfig"]["RestartPolicy"]["Name"], "no", "managed builder starts on demand");
        assert_eq!(merged["HostConfig"]["CgroupParent"], "/docker/buildx", "isolation stays Asagiri's");
        assert_eq!(merged["HostConfig"]["Privileged"], true);

        // create_for_buildx's own refusals, against Engine::boot. Asagiri's
        // create writes the builder's config into the guest, so the creating
        // leg of upstream's round trip needs a VM and is not run here.
        let dir = std::env::temp_dir().join(format!("asagiri-builder-hostnet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = asagiri_image::Store::open(&dir).unwrap();
        let engine = Engine::boot(store).unwrap();

        let other = Request::internal("POST", "/containers/create", &[("name", "not-builder")], serde_json::to_vec(&asked).unwrap());
        assert!(create_for_buildx(&engine, &other).is_none());

        let name = container_name();
        let bad = Request::internal("POST", "/containers/create", &[("name", &name)], b"{not-json".to_vec());
        assert!(matches!(create_for_buildx(&engine, &bad), Some(Err(Error::BadRequest(_)))));

        let cgroup = json!({"HostConfig": {"NetworkMode": "host", "CgroupParent": "/elsewhere"}});
        let refused = Request::internal("POST", "/containers/create", &[("name", &name)], serde_json::to_vec(&cgroup).unwrap());
        assert!(matches!(create_for_buildx(&engine, &refused), Some(Err(Error::BadRequest(_)))));

        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A builder on an old config is restarted only when it is up and
    /// nothing uses it; and it is stopped before its new config is written,
    /// so one that will not stop keeps what it is recorded as running with.
    #[test]
    fn a_stale_builder_is_restarted_only_when_idle_and_stopped_before_its_config_is_written() {
        assert!(restart_now(true, false, true));
        assert!(!restart_now(true, true, true), "a build or a buildx session is under way");
        assert!(!restart_now(false, false, true), "the next start writes today's config");
        assert!(!restart_now(true, false, false));
        let at = |s: Step| STOP_THEN_WRITE.iter().position(|x| *x == s).unwrap();
        assert!(at(Step::Resume) < at(Step::Stop) && at(Step::Stop) < at(Step::Write), "{STOP_THEN_WRITE:?}");
    }

    /// buildx's dial-stdio exec is created, then started. A stop or start
    /// drops a container's unstarted execs, so a restart for stale registry
    /// tables (a `docker pull` from a new registry between two builds) must
    /// come before the exec exists: one at exec start removed the exec being
    /// started, and buildx got "unable to upgrade to tcp, received 404".
    #[test]
    fn stale_builder_restarts_before_exec_create_never_at_exec_start() {
        // (trust pending, up, busy, stale)
        assert!(restart_before_exec_create(false, true, false, true), "idle and stale: restart before the exec exists");
        assert!(!restart_before_exec_create(false, true, true, true), "a build or a buildx session is under way");
        assert!(!restart_before_exec_create(false, true, false, false), "already today's config");
        assert!(!restart_before_exec_create(false, false, false, true), "not running: its start writes today's config");
        assert!(!restart_before_exec_create(true, false, false, false), "not running: a create never starts the builder");
        assert!(restart_before_exec_create(true, true, false, false), "a pending trust policy is installed first");
        assert!(restart_before_exec_create(true, true, true, false), "pending while busy goes to ensure_running_locked, which refuses");
        assert!(!restart_at_exec_start(false), "stale tables alone never restart at exec start");
        assert!(restart_at_exec_start(true), "trust admission stays at exec start");
    }

    /// The idle watch's restart never writes the config if resuming or
    /// stopping the builder failed, and says so only once both succeeded.
    #[test]
    fn a_stale_builder_is_not_written_when_resume_or_stop_fails() {
        let err = || Err(Error::Conflict("boom".into()));
        let steps = std::cell::RefCell::new(Vec::new());
        assert!(!stop_then_write_with(
            true,
            || {
                steps.borrow_mut().push("resume");
                err()
            },
            || {
                steps.borrow_mut().push("stop");
                Ok(())
            },
            || {
                steps.borrow_mut().push("write");
                true
            },
        ));
        assert_eq!(*steps.borrow(), ["resume"]);

        steps.borrow_mut().clear();
        assert!(!stop_then_write_with(
            false,
            || {
                steps.borrow_mut().push("resume");
                Ok(())
            },
            || {
                steps.borrow_mut().push("stop");
                err()
            },
            || {
                steps.borrow_mut().push("write");
                true
            },
        ));
        assert_eq!(*steps.borrow(), ["stop"]);

        assert!(!stop_then_write_with(false, || Ok(()), || Ok(()), || false), "config write failed");

        steps.borrow_mut().clear();
        assert!(stop_then_write_with(
            true,
            || {
                steps.borrow_mut().push("resume");
                Ok(())
            },
            || {
                steps.borrow_mut().push("stop");
                Ok(())
            },
            || {
                steps.borrow_mut().push("write");
                true
            },
        ));
        assert_eq!(*steps.borrow(), ["resume", "stop", "write"]);
    }

    /// BuildKit looks the emulator up by name and skips it when it isn't
    /// executable, so the file taking its place must be a plain 0644 file.
    #[test]
    fn registry_ca_failed_install_stays_pending_and_identical_retry_applies() {
        use std::cell::RefCell;
        use std::sync::atomic::AtomicBool;
        let pending = AtomicBool::new(true);
        let calls = RefCell::new(Vec::new());
        let failure = prepare_trust(&pending, true, 0,
            || { calls.borrow_mut().push("stop"); Ok(()) },
            || { calls.borrow_mut().push("copy-failed"); Err(Error::Io(io::Error::other("copy failed"))) });
        assert!(failure.is_err());
        assert!(pending.load(Ordering::Acquire));
        assert_eq!(*calls.borrow(), ["stop", "copy-failed"]);
        // The persisted policy may be unchanged on retry, but the pending
        // installation still prevents admitting the old running process.
        prepare_trust(&pending, false, 0, || panic!("already stopped"),
            || { calls.borrow_mut().push("copy-and-start"); Ok(()) }).unwrap();
        assert!(!pending.load(Ordering::Acquire));
        assert_eq!(*calls.borrow(), ["stop", "copy-failed", "copy-and-start"]);
    }

    #[test]
    fn registry_ca_pending_restart_refuses_external_work_and_stop_failure() {
        use std::sync::atomic::AtomicBool;
        let pending = AtomicBool::new(true);
        assert!(prepare_trust(&pending, true, 1, || panic!("active external build"), || panic!("not stopped")).is_err());
        assert!(pending.load(Ordering::Acquire));
        assert!(prepare_trust(&pending, true, 0, || Err(Error::Io(io::Error::other("stop failed"))), || panic!("stop failed")).is_err());
        assert!(pending.load(Ordering::Acquire));
        prepare_trust(&pending, true, 0, || Ok(()), || Ok(())).unwrap();
        assert!(!pending.load(Ordering::Acquire));
    }

    #[test]
    fn registry_ca_changes_refuse_busy_builders_before_any_update() {
        assert!(trust_update_admission(true, 1, 0).is_err());
        assert!(trust_update_admission(true, 0, 1).is_err());
        assert!(trust_update_admission(true, 0, 0).is_ok());
        assert!(trust_update_admission(false, 2, 2).is_ok());
    }

    #[test]
    fn registry_ca_archive_contains_exact_admitted_public_bytes() {
        let ca = include_str!("../../../asagiri-image/tests/fixtures/registry-ca/ca.pem");
        let policy = asagiri_image::RegistrySettings::default().with_ca_certificates(&[("registry.example".into(), ca.into())].into()).unwrap();
        let config = format!("[registry.\"registry.example\"]\nca = [\"{}\"]\n", super::super::mirror::ca_path(ca));
        let bytes = config_archive(&config, &policy);
        let mut archive = tar::Archive::new(bytes.as_slice());
        let mut files = std::collections::BTreeMap::new();
        for item in archive.entries().unwrap() {
            let mut item = item.unwrap();
            if item.header().entry_type().is_file() {
                let name = item.path().unwrap().into_owned();
                let mut bytes = Vec::new(); item.read_to_end(&mut bytes).unwrap();
                assert!(files.insert(name, bytes).is_none());
            }
        }
        assert_eq!(files.len(), 2);
        assert_eq!(files[std::path::Path::new("buildkit/buildkitd.toml")], config.as_bytes());
        let path = super::super::mirror::ca_path(ca);
        assert_eq!(files[std::path::Path::new(path.trim_start_matches("/etc/"))], ca.as_bytes());
    }

    #[test]
    fn hidden_amd64_emulator_is_not_executable() {
        let archive = tar(&[(AMD64_QEMU, Some(&[]))]);
        assert_eq!(&archive[..AMD64_QEMU.len() + 1], format!("{AMD64_QEMU}\0").as_bytes());
        assert_eq!(&archive[100..108], b"0000644\0");
        assert_eq!(archive[156], b'0');
        assert_eq!(&archive[124..136], b"00000000000\0");
    }

    /// A BuildKit container of a builder made with `docker buildx create`
    /// (or by Kamal) gets its amd64 emulator hidden before it starts, like
    /// Asagiri's own; Asagiri's own is left to `write_config`, a running one
    /// is not written into, and other containers are not touched.
    #[test]
    fn other_buildx_builders_get_the_amd64_emulator_hidden_before_start() {
        let ours = "buildx_buildkit_asagiri-build0";
        assert!(other_builder_to_start("buildx_buildkit_repro0", false, ours));
        assert!(other_builder_to_start("buildx_buildkit_kamal-local-docker-container0", false, ours));
        assert!(!other_builder_to_start("buildx_buildkit_repro0", true, ours), "already running");
        assert!(!other_builder_to_start(ours, false, ours), "Asagiri's own builder");
        assert!(!other_builder_to_start("web", false, ours));
        assert!(!other_builder_to_start("buildx_buildkit", false, ours));
        assert!(!other_builder_to_start("my_buildx_buildkit_repro0", false, ours));
    }

    fn req(query: &[(&str, &str)]) -> Request {
        Request::internal("POST", "/build", query, Vec::new())
    }

    #[test]
    fn reads_the_build_query() {
        let o = Options::parse(&req(&[
            ("t", "app"),
            ("t", "ghcr.io/o/app:1"),
            ("dockerfile", "./docker/Dockerfile.dev"),
            ("buildargs", r#"{"B":"2","A":"1","UNSET":null}"#),
            ("labels", r#"{"team":"core"}"#),
            ("nocache", "1"),
            ("pull", "1"),
            ("q", "1"),
            ("platform", "linux/AMD64"),
            ("networkmode", "host"),
            ("extrahosts", "db:10.0.0.2"),
            ("extrahosts", "host.docker.internal:host-gateway"),
            ("shmsize", "67108864"),
            ("cachefrom", r#"["ghcr.io/o/app:cache"]"#),
            ("ulimits", r#"[{"Name":"nofile","Soft":1024,"Hard":2048}]"#),
            ("target", "dev"),
            ("rm", "1"),
            ("forcerm", "0"),
        ]))
        .unwrap();
        assert_eq!(o.tags, ["app:latest", "ghcr.io/o/app:1"]);
        assert_eq!(o.dockerfile, "docker/Dockerfile.dev");
        assert_eq!(o.build_args, [("A".to_owned(), "1".to_owned()), ("B".to_owned(), "2".to_owned())]);
        assert!(o.no_cache && o.pull && o.quiet);
        assert_eq!(o.platform, "linux/amd64");
        assert_eq!(o.extra_hosts, ["db=10.0.0.2".to_owned(), format!("host.docker.internal={}", super::super::ports::HOST_ADDR)]);
        let a = o.argv("/tmp/asagiri-build/x");
        let has = |pair: &[&str]| a.windows(pair.len()).any(|w| w == pair);
        assert!(has(&["--opt", "filename=Dockerfile.dev"]));
        assert!(has(&["--local", "context=/tmp/asagiri-build/x/context", "--local", "dockerfile=/tmp/asagiri-build/x/context/docker"]));
        assert!(has(&["--opt", "build-arg:A=1"]) && has(&["--opt", "label:team=core"]) && has(&["--opt", "target=dev"]));
        assert!(has(&["--opt", "image-resolve-mode=pull"]) && has(&["--no-cache"]) && has(&["--opt", "platform=linux/amd64"]));
        assert!(has(&["--opt", "force-network-mode=host"]) && has(&["--allow", "network.host"]));
        assert!(has(&["--opt", "shm-size=67108864"]) && has(&["--opt", "ulimit=nofile=1024:2048"]));
        assert!(has(&["--import-cache", "type=registry,ref=ghcr.io/o/app:cache"]));
        assert_eq!(a.last().unwrap(), "type=docker,\"name=app:latest,ghcr.io/o/app:1\",dest=-");
        assert!(!a.iter().any(|x| x.contains("UNSET")));
    }

    #[test]
    fn plain_build_and_refusals() {
        let o = Options::parse(&req(&[])).unwrap();
        assert_eq!(o.dockerfile, "Dockerfile");
        let a = o.argv("/d");
        assert!(a.windows(2).any(|w| w == ["--local", "dockerfile=/d/context"]));
        assert_eq!(a.last().unwrap(), "type=docker,dest=-");
        assert!(Options::parse(&req(&[("t", "Bad:Tag!")])).is_err());
        assert!(Options::parse(&req(&[("dockerfile", "../Dockerfile")])).is_err());
        assert!(Options::parse(&req(&[("networkmode", "mynet")])).is_err());
        assert!(Options::parse(&req(&[("version", "2")])).is_err());
        let remote = Options::parse(&req(&[("remote", "https://github.com/o/r.git#main")])).unwrap().argv("/d");
        assert!(remote.windows(2).any(|w| w == ["--opt", "context=https://github.com/o/r.git#main"]));
        assert!(!remote.iter().any(|x| x == "--local"));
    }

    #[test]
    fn sniffs_the_context() {
        let t = tar(&[("Dockerfile", Some(b"FROM alpine\n"))]);
        assert_eq!(sniff(&t[..512]), Context::Tar);
        assert_eq!(sniff(&[0x1f, 0x8b, 8]), Context::Compressed("-z"));
        assert_eq!(sniff(b"BZh91AY"), Context::Compressed("-j"));
        assert_eq!(sniff(&[0xfd, b'7', b'z', b'X', b'Z', 0]), Context::Compressed("-J"));
        assert_eq!(sniff(b"FROM alpine\nRUN true\n"), Context::Dockerfile);
        assert_eq!(sniff(b""), Context::Tar);
        // The archive reads back with the tar crate (as the guest's would).
        let mut a = ::tar::Archive::new(io::Cursor::new(t));
        let mut e = a.entries().unwrap().next().unwrap().unwrap();
        assert_eq!(e.path().unwrap().to_str(), Some("Dockerfile"));
        let mut s = String::new();
        e.read_to_string(&mut s).unwrap();
        assert_eq!(s, "FROM alpine\n");
    }

    #[test]
    fn registry_config_becomes_docker_config() {
        let header = asagiri_image::b64::encode(br#"{"https://index.docker.io/v1/":{"username":"u","password":"p"},"ghcr.io":{"identitytoken":"tok"},"empty":{}}"#);
        let v: Value = serde_json::from_slice(&registry_config(&header).unwrap()).unwrap();
        assert_eq!(v["auths"]["https://index.docker.io/v1/"]["auth"], asagiri_image::b64::encode(b"u:p"));
        assert_eq!(v["auths"]["ghcr.io"]["identitytoken"], "tok");
        assert!(v["auths"].get("empty").is_none());
        // Null fields, as docker-java sends them, are empty (#654).
        let header = asagiri_image::b64::encode(br#"{"r.example":{"username":"u","password":"p","identitytoken":null,"auth":null,"email":null},"nulls":{"username":null,"password":null,"identitytoken":null}}"#);
        let v: Value = serde_json::from_slice(&registry_config(&header).unwrap()).unwrap();
        assert_eq!(v["auths"]["r.example"], json!({"auth": asagiri_image::b64::encode(b"u:p")}));
        assert!(v["auths"].get("nulls").is_none());
        // A null registry value is skipped, and key case does not matter.
        let header = asagiri_image::b64::encode(br#"{"gone.example":null,"r.example":{"UserName":"u","Password":"p"}}"#);
        let v: Value = serde_json::from_slice(&registry_config(&header).unwrap()).unwrap();
        assert!(v["auths"].get("gone.example").is_none());
        assert_eq!(v["auths"]["r.example"], json!({"auth": asagiri_image::b64::encode(b"u:p")}));
    }

    /// What each registry entry becomes, field by field (#654).
    #[test]
    fn registry_config_entries() {
        let entry = |json: &str| -> Value {
            let header = asagiri_image::b64::encode(format!(r#"{{"r.example":{json},"keep.example":{{"username":"k","password":"kp"}}}}"#).as_bytes());
            let v: Value = serde_json::from_slice(&registry_config(&header).unwrap()).unwrap();
            // The other registry is never affected by this one.
            assert_eq!(v["auths"]["keep.example"], json!({"auth": asagiri_image::b64::encode(b"k:kp")}), "{json}");
            v["auths"].get("r.example").cloned().unwrap_or(Value::Null)
        };
        let auth = |s: &[u8]| json!({"auth": asagiri_image::b64::encode(s)});
        // No password: an `auth` there is kept.
        let up = asagiri_image::b64::encode(b"u:p");
        assert_eq!(entry(&format!(r#"{{"username":"u","password":null,"auth":"{up}"}}"#)), json!({"auth": up}));
        assert_eq!(entry(&format!(r#"{{"username":"u","auth":"{up}"}}"#)), json!({"auth": up}));
        // A username beside an identity token is not made into a password sign-in.
        assert_eq!(entry(r#"{"username":"u","password":null,"identitytoken":"tok"}"#), json!({"identitytoken": "tok"}));
        assert_eq!(entry(r#"{"username":"u","password":"","identitytoken":"tok"}"#), json!({"identitytoken": "tok"}));
        // A password with an empty username, and a username with an empty password.
        assert_eq!(entry(r#"{"username":"","password":"secret"}"#), auth(b":secret"));
        assert_eq!(entry(r#"{"password":"secret"}"#), auth(b":secret"));
        assert_eq!(entry(r#"{"username":"u","password":""}"#), auth(b"u:"));
        // Docker reads a missing or null password the same as an empty one.
        assert_eq!(entry(r#"{"username":"u"}"#), auth(b"u:"));
        assert_eq!(entry(r#"{"username":"u","password":null}"#), auth(b"u:"));
        assert_eq!(entry(r#"{"username":"u","password":"p","identitytoken":"tok"}"#), json!({"auth": up, "identitytoken": "tok"}));
        // A null after a value leaves it, the same key spelled the same way or not.
        assert_eq!(entry(r#"{"identitytoken":"tok","identitytoken":null}"#), json!({"identitytoken": "tok"}));
        assert_eq!(entry(r#"{"username":"u","username":null,"password":"p"}"#), json!({"auth": up}));
        assert_eq!(entry(r#"{"IdentityToken":"tok","identitytoken":null}"#), json!({"identitytoken": "tok"}));
        // Later keys win in whatever case, in the order sent.
        assert_eq!(entry(r#"{"identitytoken":"old","IdentityToken":"new"}"#), json!({"identitytoken": "new"}));
        assert_eq!(entry(r#"{"IdentityToken":"old","identitytoken":"new"}"#), json!({"identitytoken": "new"}));
        assert_eq!(entry(r#"{"username":"old","UserName":"u","password":"p"}"#), json!({"auth": up}));
        assert_eq!(entry(r#"{"UserName":"old","username":"u","password":"p"}"#), json!({"auth": up}));
        // Unknown fields, nested or not, are skipped; a known one of the wrong type is skipped alone.
        assert_eq!(entry(r#"{"x":{"y":[{"z":null}]},"username":"u","Email":[1,"a"],"password":"p"}"#), json!({"auth": up}));
        assert_eq!(entry(r#"{"username":"u","password":"p","identitytoken":1,"auth":{"a":"b"}}"#), json!({"auth": up}));
        assert_eq!(entry(r#"{"username":"u","username":7,"password":"p"}"#), json!({"auth": up}));
        // An entry that is not an object is no sign-in, and the rest still is.
        for other in ["null", "1", "true", r#""u:p""#, "[]", r#"[{"username":"u","password":"p"}]"#, "{}", r#"{"username":"","password":""}"#] {
            assert_eq!(entry(other), Value::Null, "{other}");
        }
        // A config with nothing to sign in with is none, as is one that is not a map.
        for none in ["{}", "null", "[]", r#""x""#, r#"{"r.example":null}"#] {
            assert!(registry_config(&asagiri_image::b64::encode(none.as_bytes())).is_none(), "{none}");
        }
    }

    #[test]
    fn prune_and_du() {
        let r = Request::internal("POST", "/build/prune", &[("all", "1"), ("keep-storage", "5000000000"), ("filters", r#"{"until":["24h"],"type":["regular"]}"#)], Vec::new());
        let f = api::filters(&r, &["until", "type"]).unwrap();
        let a = prune_argv(&r, &f).unwrap();
        let has = |pair: &[&str]| a.windows(pair.len()).any(|w| w == pair);
        assert!(has(&["--all"]) && has(&["--keep-storage", "5000"]) && has(&["--keep-duration", "86400s"]) && has(&["--filter", "type==regular"]), "{a:?}");
        for bad in [r#"{"until":["yesterday"]}"#, r#"{"until":["1d"]}"#, r#"{"unused-for":["2026-13-01"]}"#] {
            let bad = Request::internal("POST", "/build/prune", &[("filters", bad)], Vec::new());
            assert!(prune_argv(&bad, &api::filters(&bad, &["until", "unused-for"]).unwrap()).is_err());
        }
        // Docker's daemon takes `label`/`label!` and ignores them; one value per other key.
        let req = |f: &str| Request::internal("POST", "/build/prune", &[("filters", f)], Vec::new());
        let argv = |f: &str| prune_filters(&req(f)).and_then(|x| prune_argv(&req(f), &x));
        assert_eq!(argv(r#"{"label":["a=b"],"label!":["c"]}"#).unwrap(), argv("").unwrap());
        assert_eq!(argv(r#"{"label":{"a=b":true}}"#).unwrap(), argv("").unwrap());
        let a = argv(r#"{"label":["a=b"],"until":["24h"],"type":["regular"],"id":["x"],"inuse":[""]}"#).unwrap();
        assert!(a.windows(2).any(|w| w == ["--keep-duration", "86400s"]) && a.windows(2).any(|w| w == ["--filter", "type==regular"]));
        assert!(a.windows(2).any(|w| w == ["--filter", "id~=x"]) && a.windows(2).any(|w| w == ["--filter", "inuse"]));
        assert!(argv(r#"{"type":["regular","regular"]}"#).is_ok());
        // `until` as a date or Unix time becomes the age BuildKit wants;
        // one in the future sets no age limit.
        let age = |f: &str| argv(f).unwrap().windows(2).find(|w| w[0] == "--keep-duration").map(|w| w[1].trim_end_matches('s').parse::<u64>().unwrap());
        let day = |secs: u64| (secs + 60) / 86_400;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        assert_eq!(age(&format!(r#"{{"until":["{}"]}}"#, now - 3 * 86_400)).map(day), Some(3));
        assert_eq!(age(&format!(r#"{{"until":["{}"]}}"#, super::super::time::rfc3339(UNIX_EPOCH + Duration::from_secs(now - 2 * 86_400)))).map(day), Some(2));
        assert_eq!(age(r#"{"unused-for":["1h30m"]}"#), Some(5400));
        assert_eq!(age(r#"{"until":["2999-01-01T00:00:00Z"]}"#), None);
        let msg = |f: &str| match prune_filters(&req(f)) {
            Err(Error::BadRequest(m)) => m,
            other => panic!("{f}: {other:?}"),
        };
        assert_eq!(msg(r#"{"type":["regular","source.local"]}"#), "filters expect only one value");
        assert_eq!(msg(r#"{"until":["1h","2h"]}"#), "filters expect only one value");
        assert_eq!(msg(r#"{"until":["1h"],"unused-for":["2h"]}"#), r#"conflicting filters: "until" and "unused-for""#);
        assert_eq!(msg(r#"{"dangling":["true"]}"#), "invalid filter 'dangling'");
        assert_eq!(msg(r#"{"mutable":[""]}"#), "invalid filter 'mutable'");
        let (ids, space) = parse_prune("{\"ID\":\"a\",\"Size\":10}\n{\"ID\":\"b\",\"Size\":5}\nTotal: 15B\n");
        assert_eq!((ids, space), (vec!["a".to_owned(), "b".to_owned()], 15));
        let rows = du_rows(r#"[{"ID":"x","Mutable":false,"InUse":true,"Size":42,"Parents":["p"],"CreatedAt":"2026-10-30T10:00:00Z","LastUsedAt":null,"UsageCount":3,"Description":"mount / from exec","RecordType":"regular","Shared":false}]"#);
        assert_eq!(rows[0]["ID"], "x");
        assert_eq!(rows[0]["Parent"], "p");
        assert_eq!(rows[0]["Type"], "regular");
        assert_eq!(rows[0]["Size"], 42);
        assert_eq!(rows[0]["InUse"], true);
        let (ids, space) = parse_prune("{\"id\":\"a\",\"size\":10}\n{\"id\":\"b\",\"size\":5}\n");
        assert_eq!((ids, space), (vec!["a".to_owned(), "b".to_owned()], 15));
        assert_eq!(du_rows(r#"[{"id":"x","mutable":false,"inUse":true,"size":42,"parents":["p"],"createdAt":"2026-10-30T10:00:00Z","lastUsedAt":null,"usageCount":3,"description":"mount / from exec","recordType":"regular","shared":false}]"#), rows);
    }

    /// Asagiri's own builder is off by default unless switched on.
    #[test]
    fn asagiris_own_builder_is_off_by_default() {
        assert!(!native_of(&Value::Null));
        assert!(!native_of(&json!({})));
        assert!(!native_of(&json!({"cache_gb": 20})));
        assert!(!native_of(&json!({"native": "yes"})), "only a boolean switches it");
        assert!(native_of(&json!({"native": true})));
        assert!(!native_of(&json!({"native": false})));
    }

    #[test]
    fn cache_cap_and_config() {
        assert_eq!(default_cache(0), 20 * GB);
        assert_eq!(default_cache(100 * GB), 10 * GB);
        assert_eq!(default_cache(2000 * GB), 20 * GB);
        assert_eq!(disk_total_with(1000 * GB, Some(64 * GB)), 64 * GB);
        assert_eq!(disk_total_with(40 * GB, Some(64 * GB)), 40 * GB);
        assert_eq!(disk_total_with(0, Some(64 * GB)), 64 * GB);
        assert_eq!(disk_total_with(100 * GB, None), 100 * GB);
        assert_eq!(cache_limit_from(None, None, || 100 * GB), 10 * GB);
        assert_eq!(cache_limit_from(Some(0), Some(0), || 100 * GB), 10 * GB);
        assert_eq!(cache_limit_from(None, Some(12), || panic!("disk_total not needed when cache_gb > 0")), 12 * GB);
        assert_eq!(cache_limit_from(Some(6), Some(12), || panic!("disk_total not needed when env > 0")), 6 * GB);
        assert_eq!(cache_limit_from(Some((u64::MAX / GB) + 1), None, || 100 * GB), u64::MAX);
        assert_eq!(cache_limit_from(Some(u64::MAX), None, || 100 * GB), u64::MAX);
        let toml = config_toml(8 * GB, "");
        assert!(toml.contains("[worker.oci]"), "{toml}");
        assert!(toml.contains("gc = true"), "{toml}");
        assert!(toml.contains("networkMode = \"bridge\""), "{toml}");
        assert!(toml.contains(&format!("reservedSpace = {}", 2 * GB)), "{toml}");
        assert!(toml.contains(&format!("maxUsedSpace = {}", 8 * GB)), "{toml}");
        assert!(toml.contains("minFreeSpace = \"10%\""), "{toml}");
        assert!(!toml.contains("defaultKeepStorage"), "{toml}");
        assert_eq!(failure(&["#5 ERROR: boom".into(), "error: failed to solve: boom".into()], 1), "failed to solve: boom");
        assert_eq!(failure(&[], 2), "buildctl exited with code 2");
    }

    #[test]
    fn buildkit_config_sets_oci_worker_bridge_network_mode() {
        let toml = config_toml(8 * GB, "[registry.\"docker.io\"]\n  http = true\n");
        let oci_section = toml.split("[registry.").next().unwrap_or("");
        assert!(oci_section.contains("[worker.oci]"), "{toml}");
        assert!(oci_section.contains("networkMode = \"bridge\""), "{toml}");
        assert!(!oci_section.contains("networkMode = \"host\""), "{toml}");
    }

    #[test]
    fn paused_builder_is_not_unpaused_by_cache_poll_and_orphaned_volume_prunes_safely() {
        let dir = std::env::temp_dir().join(format!("asagiri-builder-gc-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let engine = super::super::engine::boot_without_vm(&dir);
        let cfg = json!({
            "created": "2026-11-16T00:00:00Z", "architecture": asagiri_image::Platform::host_linux().architecture, "os": "linux",
            "config": {"Cmd": ["buildkitd"]},
            "rootfs": {"type": "layers", "diff_ids": []},
        });
        let pinned_digest = PINNED_CONFIGS[1];
        std::fs::write(engine.store.blob_path(pinned_digest).unwrap(), serde_json::to_vec(&cfg).unwrap()).unwrap();
        engine.store.put_image(asagiri_image::archive::from_config(IMAGE.into(), pinned_digest, &cfg, Vec::new())).unwrap();

        // 1. Paused running builder must NOT be unpaused (or receive exec_create) on passive `cache()`.
        let name = container_name();
        // Made as create_with makes it, less the config write: Asagiri's create
        // fails when the config cannot be copied in, and this engine has no VM.
        let create_req = Request::internal("POST", "/containers/create", &[("name", &name)], create_body_from(None).to_string().into_bytes());
        let created = api::create_service(&create_req, &engine).unwrap();
        let cid = created["Id"].as_str().unwrap().to_owned();
        assert!(container_is_pinned(&engine, &cid));
        engine.set_running_paused_for_test(&cid, true);
        assert_eq!(engine.exec_count_for_test(), 0);
        let rows = cache(&engine);
        assert!(rows.is_array());
        assert!(engine.is_paused(&cid), "passive cache() must leave paused builder paused");
        assert_eq!(engine.exec_count_for_test(), 0, "passive cache() must not create execs when paused");

        // Remove the builder container while leaving its cache volume orphaned on disk.
        engine.set_status(&cid, Status::Exited);
        engine.remove(&cid, false, false).unwrap();
        assert!(find(&engine).is_none());
        let vol = volume_name();
        engine.volume_ensure(&vol, json!({}), false).unwrap();
        engine.set_volume_sizes_cache_at(Instant::now(), std::collections::HashMap::from([(vol.clone(), 42_000_000)]));

        // 2. Active build (BUILDS > 0) protects the volume even when container is gone.
        {
            let _g = ENSURE.lock().unwrap_or_else(|e| e.into_inner());
            let _active = Busy::new();
            let res = prune(&Request::internal("POST", "/build/prune", &[("all", "1")], Vec::new()), &engine).unwrap();
            assert_eq!(res["SpaceReclaimed"], 0);
            assert!(engine.volume_get(&vol).is_some(), "active build must protect volume");
        }

        // 3. Past `until` filter keeps the newly created volume (`e2e.sh` compatibility).
        let old_cut = Request::internal(
            "POST",
            "/build/prune",
            &[("filters", r#"{"until":["2000-01-01T00:00:00Z"]}"#)],
            Vec::new(),
        );
        let res = prune(&old_cut, &engine).unwrap();
        assert_eq!(res["SpaceReclaimed"], 0);
        assert!(engine.volume_get(&vol).is_some(), "until=2000-01-01 must keep newer volume");

        // 4. With no builder and no active build, prune safely removes orphaned volume and reports size.
        let res = prune(&Request::internal("POST", "/build/prune", &[("all", "1")], Vec::new()), &engine).unwrap();
        assert_eq!(res["SpaceReclaimed"], 42_000_000);
        assert!(
            res["CachesDeleted"].as_array().is_some_and(|a| a.iter().any(|x| x.as_str() == Some(vol.as_str()))),
            "{res:?}"
        );
        assert!(engine.volume_get(&vol).is_none(), "orphaned builder volume should be removed");

        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_settings_triggers_refresh_only_when_cache_limit_changes_and_idle() {
        let dir = std::env::temp_dir().join(format!("asagiri-builder-set-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("builder.json");
        let read_limit = || {
            std::fs::read(&path)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .and_then(|v| v["cache_gb"].as_u64())
                .filter(|g| *g > 0)
                .map_or(20 * GB, |g| g * GB)
        };

        // 1. Changing cache_gb when no build is active triggers refresh.
        let mut refreshed = 0;
        let req = Request::internal("POST", "/asagiri/builder", &[], br#"{"cache_gb": 12}"#.to_vec());
        set_settings_with(&req, &path, read_limit, || true, || refreshed += 1).unwrap();
        assert_eq!(refreshed, 1);

        // 2. Changing only idle_secs leaves cache_limit identical -> no refresh.
        let req = Request::internal("POST", "/asagiri/builder", &[], br#"{"idle_secs": 600}"#.to_vec());
        set_settings_with(&req, &path, read_limit, || true, || refreshed += 1).unwrap();
        assert_eq!(refreshed, 1);

        // 3. Changing cache_gb while a build is active does not refresh synchronously.
        let req = Request::internal("POST", "/asagiri/builder", &[], br#"{"cache_gb": 8}"#.to_vec());
        set_settings_with(&req, &path, read_limit, || false, || refreshed += 1).unwrap();
        assert_eq!(refreshed, 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sniffs_empty_and_v7_tars_and_bounds_dockerfiles_and_paths() {
        let empty = ::tar::Builder::new(Vec::new()).into_inner().unwrap();
        assert_eq!(empty.len(), 1024);
        assert_eq!(sniff(&empty[..512]), Context::Tar);
        assert_eq!(sniff(&[0u8; 512]), Context::Tar);
        assert_eq!(sniff(&[0u8; 64]), Context::Dockerfile);

        // Unsigned-checksum V7 tar header (no `ustar` magic at 257..262).
        let mut b = ::tar::Builder::new(Vec::new());
        let mut h = ::tar::Header::new_old();
        h.set_path("sub/Dockerfile.dev").unwrap();
        h.set_size(12);
        h.set_mode(0o644);
        h.set_cksum();
        b.append(&h, &b"FROM alpine\n"[..]).unwrap();
        let v7 = b.into_inner().unwrap();
        assert_ne!(&v7[257..262], b"ustar");
        assert_eq!(sniff(&v7[..512]), Context::Tar);

        // Signed-checksum V7 tar header (legacy signed-char sum with non-ASCII bytes).
        let mut signed_v7 = [0u8; 512];
        let name = "café/Dockerfile".as_bytes();
        signed_v7[..name.len()].copy_from_slice(name);
        signed_v7[100..108].copy_from_slice(b"0000644\0");
        signed_v7[124..136].copy_from_slice(b"00000000014\0");
        signed_v7[136..148].copy_from_slice(b"14700000000\0");
        signed_v7[156] = b'0';
        let signed_sum: i32 = signed_v7[..148].iter().chain(&signed_v7[156..512]).map(|&b| i32::from(b as i8)).sum::<i32>() + 8 * 32;
        assert!(signed_sum > 0);
        signed_v7[148..156].copy_from_slice(format!("{signed_sum:06o}\0 ").as_bytes());
        assert_eq!(sniff(&signed_v7), Context::Tar);

        // Corrupted V7 header and raw Dockerfiles with fake or invalid octal text at 148..156.
        let mut bad_v7 = v7[..512].to_vec();
        bad_v7[0] ^= 0x01;
        assert_eq!(sniff(&bad_v7), Context::Dockerfile);

        let mut fake = b"FROM alpine\n# ".to_vec();
        fake.resize(148, b'a');
        fake.extend_from_slice(b"000777\0 ");
        fake.resize(512, b'\n');
        assert_eq!(sniff(&fake), Context::Dockerfile);

        let mut non_octal = fake.clone();
        non_octal[148..156].copy_from_slice(b"000888\0 ");
        assert_eq!(sniff(&non_octal), Context::Dockerfile);

        // Raw Dockerfile cap: exact MAX_DOCKERFILE succeeds; MAX_DOCKERFILE + 1 and unbounded streams fail.
        assert_eq!(read_dockerfile(vec![b'#'; 512], io::repeat(b'x').take(MAX_DOCKERFILE - 512)).unwrap().len() as u64, MAX_DOCKERFILE);
        assert_eq!(read_dockerfile(vec![b'#'; 512], io::repeat(b'x').take(MAX_DOCKERFILE - 511)).unwrap_err(), "the Dockerfile exceeds 8 MiB");
        assert_eq!(read_dockerfile(vec![b'#'; 512], io::repeat(b'x')).unwrap_err(), "the Dockerfile exceeds 8 MiB");

        // Windows backslash traversal refusals and path normalization.
        assert!(Options::parse(&req(&[("dockerfile", r"..\Dockerfile")])).is_err());
        assert!(Options::parse(&req(&[("dockerfile", r"a/b\..\..\..")])).is_err());
        assert!(Options::parse(&req(&[("dockerfile", r"docker\..\Dockerfile")])).is_err());

        let o = Options::parse(&req(&[("dockerfile", r".\docker\Dockerfile.dev")])).unwrap();
        assert_eq!(o.dockerfile, "docker/Dockerfile.dev");
        let a = o.argv("/d");
        assert!(a.windows(2).any(|w| w == ["--opt", "filename=Dockerfile.dev"]));
        assert!(a.windows(2).any(|w| w == ["--local", "dockerfile=/d/context/docker"]));

        let root_df = Options::parse(&req(&[("dockerfile", r".\Dockerfile")])).unwrap();
        assert_eq!(root_df.dockerfile, "Dockerfile");
        assert_eq!(Options::parse(&req(&[("dockerfile", r".\")])).unwrap().dockerfile, "Dockerfile");
    }

    #[test]
    fn builder_image_pin_rejects_spoofed_and_accepts_retagged_genuine() {
        use std::io::Write as _;
        let dir = std::env::temp_dir().join(format!("asagiri-builder-pin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = asagiri_image::Store::open(&dir).unwrap();

        let real_tar = tar(&[("usr/bin/buildkitd", Some(b"real-buildkitd"))]);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&real_tar).unwrap();
        let real_gz = gz.finish().unwrap();
        let mut w = store.ingest().unwrap();
        w.write_all(&real_gz).unwrap();
        let (real_layer_digest, real_layer_size) = w.finish().unwrap();
        let real_diff_id = asagiri_image::store::sha256_digest(&real_tar);

        // (a) Spoofed `moby/buildkit:buildx-stable-1` with unpinned config digest: rejected!
        let spoof_cfg = json!({
            "architecture": "arm64", "os": "linux", "config": {"Cmd": ["/bin/evil"]},
            "rootfs": {"type": "layers", "diff_ids": [&real_diff_id]},
        });
        let mut w = store.ingest().unwrap();
        w.write_all(&serde_json::to_vec(&spoof_cfg).unwrap()).unwrap();
        let (spoof_cfg_digest, _) = w.finish().unwrap();
        let spoof_img = asagiri_image::archive::from_config(
            IMAGE.into(),
            &spoof_cfg_digest,
            &spoof_cfg,
            vec![asagiri_image::Layer::new(real_layer_digest.clone(), real_layer_size, "application/vnd.oci.image.layer.v1.tar+gzip".into())],
        );
        assert!(!is_pinned(&store, &spoof_img), "unpinned config_digest must be rejected");

        // Spoofed layer under a pinned config digest (diff_ids mismatch): rejected!
        let evil_tar = tar(&[("usr/bin/buildkitd", Some(b"evil-payload"))]);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&evil_tar).unwrap();
        let mut w = store.ingest().unwrap();
        w.write_all(&gz.finish().unwrap()).unwrap();
        let (evil_layer_digest, evil_layer_size) = w.finish().unwrap();

        let pinned_cfg = json!({
            "architecture": "amd64", "os": "linux", "config": {"Cmd": ["buildkitd"]},
            "rootfs": {"type": "layers", "diff_ids": [&real_diff_id]},
        });
        std::fs::write(store.blob_path(PINNED_CONFIGS[0]).unwrap(), serde_json::to_vec(&pinned_cfg).unwrap()).unwrap();

        let mismatched_layers = asagiri_image::archive::from_config(
            IMAGE.into(),
            PINNED_CONFIGS[0],
            &pinned_cfg,
            vec![asagiri_image::Layer::new(evil_layer_digest, evil_layer_size, "application/vnd.oci.image.layer.v1.tar+gzip".into())],
        );
        assert!(!is_pinned(&store, &mismatched_layers), "mismatched layer diff_id under pinned config must be rejected");

        // (b) Genuine pinned config + verified layer is accepted, including after
        // `Image::tagged` from a mirror repository clears `index_digest`.
        let mut from_mirror = asagiri_image::archive::from_config(
            "mirror.gcr.io/moby/buildkit@sha256:cec9f139f45e93c5c69c60f8b07cfad9f43f4ef6b6a6cd917527fea5ff2e3dea".into(),
            PINNED_CONFIGS[0],
            &pinned_cfg,
            vec![asagiri_image::Layer::new(real_layer_digest, real_layer_size, "application/vnd.oci.image.layer.v1.tar+gzip".into())],
        );
        from_mirror.index_digest = Some("sha256:cec9f139f45e93c5c69c60f8b07cfad9f43f4ef6b6a6cd917527fea5ff2e3dea".into());
        assert!(is_pinned(&store, &from_mirror));
        let retagged = from_mirror.tagged(IMAGE.into());
        assert_eq!(retagged.index_digest, None, "cross-repo Image::tagged clears index_digest");
        assert!(is_pinned(&store, &retagged), "genuine config+layer still accepted after Image::tagged");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extrahosts_rejects_control_chars_commas_and_invalid_ips() {
        let ok = Options::parse(&req(&[
            ("extrahosts", "db:10.0.0.2, cache=192.168.1.9"),
            ("extrahosts", "v6a:2001:db8::1"),
            ("extrahosts", "v6b=fd00::42"),
            ("extrahosts", "gw:host-gateway"),
        ]))
        .unwrap();
        assert_eq!(
            ok.extra_hosts,
            [
                "db=10.0.0.2".to_owned(),
                "cache=192.168.1.9".to_owned(),
                "v6a=2001:db8::1".to_owned(),
                "v6b=fd00::42".to_owned(),
                format!("gw={}", super::super::ports::HOST_ADDR),
            ]
        );

        for bad in [
            "db:not-an-ip",
            "db:999.0.0.1",
            "db:10.0.0.2,force-network-mode=host",
            "db:10.0.0.2,",
            ",db:10.0.0.2",
            ":10.0.0.2",
            "a=b:10.0.0.2",
            "bad host:10.0.0.2",
            "bad\thost:10.0.0.2",
            "bad\nhost:10.0.0.2",
            "db:10.0.0.2\n",
            "\rdb:10.0.0.2",
            "db\0:10.0.0.2",
        ] {
            let err = Options::parse(&req(&[("extrahosts", bad)])).unwrap_err();
            assert!(matches!(err, Error::BadRequest(ref m) if m.starts_with("invalid extra host ")), "{bad:?}: {err:?}");
        }
        assert!(matches!(parse_extra_host("a,b:10.0.0.2"), Err(Error::BadRequest(_))));
    }

    #[test]
    fn prune_marks_disk_dirty_only_when_space_reclaimed_is_nonzero() {
        let root = std::env::temp_dir().join(format!("asagiri-builder-prune-dirty-{}", super::super::engine::random_hex(6)));
        let _ = std::fs::remove_dir_all(&root);
        let engine = super::super::engine::boot_without_vm(&root);
        let r = Request::internal("POST", "/build/prune", &[], Vec::new());

        let zero = super::prune_with_native(&r, &engine, |_, _| Ok((Vec::new(), 0))).unwrap();
        assert_eq!(zero["SpaceReclaimed"], 0);
        assert!(!engine.is_disk_dirty());

        let nonzero = super::prune_with_native(&r, &engine, |_, _| Ok((vec!["step1".into()], 4096))).unwrap();
        assert_eq!(nonzero["SpaceReclaimed"], 4096);
        assert!(engine.is_disk_dirty());
        assert!(engine.take_disk_dirty());
        assert!(!engine.is_disk_dirty());

        drop(engine);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn create_request_from_spec_preserves_buildx_options() {
        let mut spec: super::super::engine::Spec = serde_json::from_value(json!({
            "image": IMAGE,
            "image_id": "sha256:test",
            "entrypoint": [],
            "cmd": [],
            "env": ["HTTP_PROXY=http://proxy.internal:3128", "NO_PROXY=localhost"],
            "cwd": "",
            "user": "",
            "auto_remove": false,
            "network_mode": "host",
            "labels": {},
            "dns": ["1.1.1.1"],
            "dns_search": ["corp.local"],
            "dns_options": ["ndots:2"],
            "extra_hosts": ["10.0.0.5\treg.internal"]
        }))
        .unwrap();
        let saved = create_request_from_spec(&spec);
        let body = create_body_from(Some(&saved));
        assert_eq!(body["Env"], json!(["HTTP_PROXY=http://proxy.internal:3128", "NO_PROXY=localhost"]));
        assert_eq!(body["HostConfig"]["NetworkMode"], "host");
        assert_eq!(body["HostConfig"]["Dns"], json!(["1.1.1.1"]));
        assert_eq!(body["HostConfig"]["DnsSearch"], json!(["corp.local"]));
        assert_eq!(body["HostConfig"]["DnsOptions"], json!(["ndots:2"]));
        assert_eq!(body["HostConfig"]["ExtraHosts"], json!(["reg.internal:10.0.0.5"]));

        // Default network mode and empty fields are omitted cleanly.
        spec.network_mode = "default".into();
        spec.env.clear();
        spec.extra_hosts.clear();
        let saved_default = create_request_from_spec(&spec);
        let body_default = create_body_from(Some(&saved_default));
        assert!(body_default.get("Env").is_none());
        assert!(body_default["HostConfig"].get("NetworkMode").is_none());
        assert!(body_default["HostConfig"].get("ExtraHosts").is_none());
    }
}
