//! Builds: BuildKit's history of `docker build`s on Asagiri, for the window's
//! Builds view, read through `docker buildx history` (ls, inspect, logs).
//!
//! Only builders whose BuildKit container already exists on Asagiri's engine
//! are asked: asking any other would make buildx create one (and pull
//! moby/buildkit). Asking a stopped one starts it, which wakes the VM, so
//! the window asks only while the Builds view is open.

use std::collections::HashMap;
use std::io;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::flavor::{CONTEXT, Name};

/// Asagiri's BuildKit builder, a docker-container one on Asagiri's context.
pub const BUILDER: Name = Name("asagiri-build", "asagiri-dev-build");

fn buildx(args: &[&str]) -> io::Result<(String, String)> {
    let docker = crate::client::docker_cli().ok_or_else(|| io::Error::other("no docker CLI found (Asagiri.app bundles one)"))?;
    let mut cmd = Command::new(docker);
    // No console window flashing up from Asagiri's window on Windows.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let out = cmd.args(["--context", CONTEXT.get(), "buildx"]).args(args).stdin(Stdio::null()).output()?;
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned());
    if !out.status.success() {
        let msg = stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("buildx failed").trim_start_matches("ERROR: ").to_owned();
        return Err(io::Error::other(msg));
    }
    Ok((stdout, stderr))
}

/// Every JSON value in `s`, whether one per line or run together.
fn values(s: &str) -> Vec<Value> {
    serde_json::Deserializer::from_str(s).into_iter::<Value>().map_while(Result::ok).collect()
}

/// Existing builders on Asagiri, with its managed backend listed only once.
/// No buildx plugin (a distribution's plain docker CLI) means no builds yet, not an error.
fn builders() -> io::Result<Vec<String>> {
    // Determine whether any history can exist before buildx ls: querying the
    // Docker driver can start BuildKit, and a fresh engine must stay empty.
    let managed = crate::client::get_background("/asagiri/builder")?;
    let have = crate::client::get_background("/containers/json?all=1")?;
    let have: Vec<String> = have.as_array().into_iter().flatten()
        .flat_map(|c| c["Names"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(|n| n.trim_start_matches('/').to_owned())))
        .collect();
    let existing = managed["state"].as_str().is_some_and(|s| s != "none");
    if !existing && !have.iter().any(|name| name.starts_with("buildx_buildkit_")) {
        return Ok(Vec::new());
    }
    // Without the plugin, docker reads `buildx` as an unknown command or flag.
    if buildx(&["version"]).is_err() {
        return Ok(Vec::new());
    }
    let (out, _) = buildx(&["ls", "--format", "json"])?;
    let builtin = crate::buildwith::places().is_ok_and(|p| p.builtin());
    #[cfg(unix)]
    let endpoint = format!("unix://{}", crate::client::socket()?.display());
    #[cfg(windows)]
    let endpoint = format!("npipe://{}", crate::client::pipe().replace('\\', "/"));
    Ok(history_builders(&out, &have, existing, builtin, CONTEXT.get(), BUILDER.get(), &endpoint))
}

// Buildx preserves the spelling used when registering a Windows pipe.
fn same_endpoint(node: &str, endpoint: &str) -> bool {
    node == endpoint || (endpoint.starts_with("npipe://") && node.replace('\\', "/").eq_ignore_ascii_case(endpoint))
}

fn history_builders(out: &str, have: &[String], managed: bool, builtin: bool, context: &str, legacy: &str, endpoint: &str) -> Vec<String> {
    let builders = values(out);
    let registered_legacy = builders.iter().any(|b| b["Name"] == legacy && b["Driver"] == "docker-container");
    let context_driver = builders.iter().any(|b| b["Name"] == context && b["Driver"] == "docker"
        && b["Nodes"].as_array().into_iter().flatten().any(|n| n["Endpoint"] == context
            || n["Endpoint"].as_str().is_some_and(|node| same_endpoint(node, endpoint))));
    let mut names: Vec<String> = builders.into_iter()
        .filter(|b| b["Driver"] == "docker-container")
        .filter(|b| {
            b["Nodes"].as_array().into_iter().flatten().any(|n| {
                (n["Endpoint"] == context || n["Endpoint"].as_str().is_some_and(|node| same_endpoint(node, endpoint))) && n["Name"].as_str().is_some_and(|name| {
                    name != format!("{legacy}0") && have.iter().any(|c| *c == format!("buildx_buildkit_{name}"))
                })
            })
        })
        .filter_map(|b| b["Name"].as_str().map(str::to_owned))
        .collect();
    if managed {
        // A manually configured context can use the engine driver without a setup record.
        names.push(if builtin || (!registered_legacy && context_driver) { context } else { legacy }.to_owned());
    }
    names.sort();
    names.dedup();
    names
}

/// The newest builds first, from every builder: {builder, id, name, status,
/// started, completed, steps, cached}.
pub fn list() -> io::Result<Vec<Value>> {
    let mut all = Vec::new();
    for b in builders()? {
        let Ok((out, _)) = buildx(&["history", "ls", "--builder", &b, "--format", "json"]) else { continue };
        for r in values(&out) {
            let id = r["ref"].as_str().unwrap_or_default().rsplit('/').next().unwrap_or_default().to_owned();
            all.push(json!({
                "builder": b, "id": id, "name": r["name"], "status": r["status"],
                "started": r["created_at"], "completed": r["completed_at"],
                "steps": r["total_steps"], "done": r["completed_steps"], "cached": r["cached_steps"],
            }));
        }
    }
    all.sort_by(|a, b| b["started"].as_str().cmp(&a["started"].as_str()));
    all.truncate(300);
    Ok(all)
}

/// One build: the record, its steps in the order they ran (each with its
/// start, end, cached, error and output) and its warnings.
pub fn detail(builder: &str, id: &str) -> io::Result<Value> {
    if !id.bytes().all(|b| b.is_ascii_alphanumeric()) || builder.starts_with('-') {
        return Err(io::Error::other("not a build"));
    }
    let (info, _) = buildx(&["history", "inspect", "--builder", builder, id, "--format", "json"])?;
    let info: Value = serde_json::from_str(&info).map_err(io::Error::other)?;
    // The raw progress stream goes to stderr.
    let (_, raw) = buildx(&["history", "logs", "--builder", builder, "--progress", "rawjson", id]).unwrap_or_default();

    let mut order: Vec<String> = Vec::new();
    let mut steps: HashMap<String, Value> = HashMap::new();
    let mut logs: HashMap<String, String> = HashMap::new();
    let mut warnings = Vec::new();
    for ev in values(&raw) {
        for v in ev["vertexes"].as_array().into_iter().flatten() {
            let Some(d) = v["digest"].as_str() else { continue };
            let s = steps.entry(d.to_owned()).or_insert_with(|| json!({"name": v["name"], "started": null, "completed": null, "cached": false, "error": null}));
            if let Some(t) = v["started"].as_str()
                && (s["started"].is_null() || s["started"].as_str() > Some(t))
            {
                s["started"] = t.into();
                if !order.iter().any(|o| o == d) {
                    order.push(d.to_owned());
                }
            }
            if let Some(t) = v["completed"].as_str()
                && s["completed"].as_str() < Some(t)
            {
                s["completed"] = t.into();
            }
            if v["cached"] == true {
                s["cached"] = true.into();
            }
            if let Some(e) = v["error"].as_str() {
                s["error"] = e.into();
            }
        }
        for l in ev["logs"].as_array().into_iter().flatten() {
            if let (Some(d), Some(data)) = (l["vertex"].as_str(), l["data"].as_str()) {
                let text = logs.entry(d.to_owned()).or_default();
                if text.len() < 256 * 1024 {
                    text.push_str(&String::from_utf8_lossy(&unbase64(data)));
                }
            }
        }
        for w in ev["warnings"].as_array().into_iter().flatten() {
            let text = |v: &Value| String::from_utf8_lossy(&unbase64(v.as_str().unwrap_or_default())).into_owned();
            warnings.push(json!({
                "text": text(&w["short"]),
                "detail": w["detail"].as_array().into_iter().flatten().map(text).collect::<Vec<_>>().join(" "),
                "url": w["url"],
                "line": w["range"][0]["start"]["line"],
            }));
        }
    }
    // Steps that never started (skipped after an error) go last, in the definition's order.
    for d in steps.keys().cloned().collect::<Vec<_>>() {
        if !order.contains(&d) {
            order.push(d);
        }
    }
    let steps: Vec<Value> = order
        .iter()
        .filter_map(|d| {
            let mut s = steps.remove(d)?;
            s["log"] = logs.remove(d).unwrap_or_default().into();
            Some(s)
        })
        .collect();
    let error = &info["Error"];
    Ok(json!({
        "builder": builder, "id": id,
        "name": info["Name"], "status": info["Status"], "started": info["StartedAt"], "completed": info["CompletedAt"],
        "context": info["Context"], "dockerfile": info["Dockerfile"],
        "total": info["NumTotalSteps"], "done": info["NumCompletedSteps"], "cached": info["NumCachedSteps"],
        "error": if error.is_null() { Value::Null } else {
            json!({"message": error["Message"], "step": error["Name"], "source": String::from_utf8_lossy(&unbase64(error["Sources"].as_str().unwrap_or_default()))})
        },
        "steps": steps, "warnings": warnings,
    }))
}

/// The image a build made, per platform: its layers (compressed size, the
/// instruction that made each, whether it came from the base image) and its
/// config, read from the manifest and config BuildKit keeps with the record.
/// Builds that made no image (cache only, or failed) have none.
pub fn layers(builder: &str, id: &str) -> io::Result<Value> {
    if !id.bytes().all(|b| b.is_ascii_alphanumeric()) || builder.starts_with('-') {
        return Err(io::Error::other("not a build"));
    }
    let (info, _) = buildx(&["history", "inspect", "--builder", builder, id, "--format", "json"])?;
    let info: Value = serde_json::from_str(&info).map_err(io::Error::other)?;
    let attachment = |digest: &str| -> io::Result<Value> {
        let ok = digest.strip_prefix("sha256:").is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()));
        if !ok {
            return Err(io::Error::other("not a digest"));
        }
        let (out, _) = buildx(&["history", "inspect", "attachment", "--builder", builder, id, digest])?;
        serde_json::from_str(&out).map_err(io::Error::other)
    };
    let mut images = Vec::new();
    for a in info["Attachments"].as_array().into_iter().flatten() {
        if a["Type"] != "application/vnd.oci.image.manifest.v1+json" && a["Type"] != "application/vnd.docker.distribution.manifest.v2+json" {
            continue;
        }
        let Some(digest) = a["Digest"].as_str() else { continue };
        let Ok(manifest) = attachment(digest) else { continue };
        let config = manifest["config"]["digest"].as_str().and_then(|d| attachment(d).ok()).unwrap_or(Value::Null);
        images.push(image(&manifest, &config, a["Platform"].as_str()));
    }
    Ok(json!({"builder": builder, "id": id, "images": images, "materials": info["Materials"]}))
}

/// An image in Asagiri's store, pulled or built, the same way: read from the
/// store's files, so the engine isn't asked and the VM isn't woken. Not on
/// Windows, whose store is inside WSL.
#[cfg(not(windows))]
pub fn image_layers(name: &str) -> io::Result<Value> {
    let store = asagiri_image::Store::open(asagiri_image::Store::default_root()?)?;
    let (i, manifest, config) = stored(&store, name)?;
    Ok(json!({"name": name, "images": [image(&manifest, &config, Some(&i.platform))], "materials": []}))
}

/// An image in the store by name or ID, with a manifest made from its layers
/// and its config.
#[cfg(not(windows))]
pub(crate) fn stored(store: &asagiri_image::Store, name: &str) -> io::Result<(asagiri_image::Image, Value, Value)> {
    let found = match store.find(name)? {
        Some(i) => Some(i),
        // An untagged image goes by its ID, whole or the window's short form.
        None => {
            let id = name.trim_start_matches("sha256:");
            store.images()?.into_iter().find(|i| !id.is_empty() && i.config_digest.trim_start_matches("sha256:").starts_with(id))
        }
    };
    let i = found.ok_or_else(|| io::Error::other(format!("no image {name} in Asagiri")))?;
    let manifest = json!({"config": {"digest": i.config_digest}, "layers": i.layers.iter().map(|l| json!({"size": l.size, "digest": l.digest})).collect::<Vec<_>>()});
    let config: Value = serde_json::from_slice(&store.read_config(&i.config_digest)?).map_err(io::Error::other)?;
    Ok((i, manifest, config))
}

/// One platform's image: the config's history lines paired with the
/// manifest's layers (lines marked `empty_layer` add none).
pub(crate) fn image(manifest: &Value, config: &Value, platform: Option<&str>) -> Value {
    // BuildKit dates every history line a build writes with the image's own
    // time (cached steps too), the classic builder with each step's: a line
    // dated well before the image (an hour) came with the base image. The base's
    // lines come first, so the first newer line ends them: a COPY whose cache
    // dates from an older build is still this image's own.
    let made = crate::daemon::time::parse_unix(config["created"].as_str().unwrap_or_default());
    let mut sizes = manifest["layers"].as_array().into_iter().flatten().map(|l| (l["size"].as_u64().unwrap_or(0), l["digest"].clone()));
    let mut rows = Vec::new();
    let mut in_base = made > 0;
    for h in config["history"].as_array().into_iter().flatten() {
        let empty = h["empty_layer"] == true;
        let (size, digest) = if empty { (0, Value::Null) } else { sizes.next().unwrap_or((0, Value::Null)) };
        let created = h["created"].as_str().unwrap_or_default();
        in_base = in_base && crate::daemon::time::parse_unix(created) < made - 3600;
        rows.push(json!({
            "by": h["created_by"].as_str().unwrap_or_default().trim_end_matches(" # buildkit"),
            "size": size, "digest": digest, "empty": empty, "created": created,
            "base": in_base,
        }));
    }
    // Layers the history doesn't describe (a config without history).
    for (size, digest) in sizes {
        rows.push(json!({"by": "", "size": size, "digest": digest, "empty": false, "created": "", "base": false}));
    }
    let c = &config["config"];
    json!({
        "platform": platform.map(str::to_owned).unwrap_or_else(|| format!("{}/{}", config["os"].as_str().unwrap_or("linux"), config["architecture"].as_str().unwrap_or("?"))),
        "size": manifest["layers"].as_array().into_iter().flatten().filter_map(|l| l["size"].as_u64()).sum::<u64>(),
        // The image's ID, to find it among Asagiri's images.
        "config_digest": manifest["config"]["digest"],
        "layers": rows,
        "config": {
            "cmd": c["Cmd"], "entrypoint": c["Entrypoint"], "workdir": c["WorkingDir"], "user": c["User"],
            "env": c["Env"], "ports": c["ExposedPorts"].as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()),
            "labels": c["Labels"], "volumes": c["Volumes"].as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()),
            "healthcheck": c["Healthcheck"]["Test"], "stopsignal": c["StopSignal"],
        },
    })
}

/// Removes a build from the history.
pub fn remove(builder: &str, id: &str) -> io::Result<()> {
    if !id.bytes().all(|b| b.is_ascii_alphanumeric()) || builder.starts_with('-') {
        return Err(io::Error::other("not a build"));
    }
    already_gone(buildx(&["history", "rm", "--builder", builder, id]).map(|_| ()), id, || listed(builder, id))
}

/// A build another removal got to first (a second click, or several removed
/// at once) is removed. BuildKit then answers `lease "ref_<id>": not found`,
/// which showed as "Couldn't remove the build". It answers the same for a
/// build still running, which stays: so only a build `builder`'s history no
/// longer lists counts as removed, and a listing that fails keeps the error.
fn already_gone(result: io::Result<()>, id: &str, listed: impl FnOnce() -> io::Result<bool>) -> io::Result<()> {
    match result {
        Err(e) if e.to_string().contains(&format!("lease \"ref_{id}\": not found")) && matches!(listed(), Ok(false)) => Ok(()),
        r => r,
    }
}

/// Whether `builder`'s history still has build `id` (its refs end in the id).
fn listed(builder: &str, id: &str) -> io::Result<bool> {
    let (out, _) = buildx(&["history", "ls", "--builder", builder, "--format", "json"])?;
    for row in serde_json::Deserializer::from_str(&out).into_iter::<Value>() {
        let row = row?;
        let reference = row["ref"].as_str().filter(|r| !r.is_empty()).ok_or_else(|| io::Error::other("missing build history ref"))?;
        if reference.rsplit('/').next() == Some(id) { return Ok(true); }
    }
    Ok(false)
}

/// Standard base64, padding optional; anything else is skipped.
fn unbase64(s: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let (mut out, mut acc, mut bits) = (Vec::with_capacity(s.len() * 3 / 4), 0u32, 0);
    for v in s.bytes().filter_map(val) {
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

/// buildx's docker-container builder `asagiri-build` on the Asagiri context,
/// loading every build into Asagiri. Its BuildKit is the daemon's managed
/// builder (daemon/builder.rs): the daemon makes that container when buildx
/// first looks for it, starts it on demand and stops it when idle, so this
/// only registers the name with buildx and makes it the builder docker uses
/// for Asagiri. Without buildx there is nothing to do: `docker build` sends
/// the classic POST /build, which the daemon runs in the same BuildKit.
/// The window calls this once the daemon answers: the builder setup skips
/// when the daemon is not up yet.
pub fn ensure_builder() {
    let _ = builder();
}

pub fn builder() -> io::Result<bool> {
    builder_with(PreferenceErrors::Warn)
}

/// Recovery needs to report a saved choice that could not be restored.
/// Interactive setup keeps its existing best-effort preference warning.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn restore_builder() -> io::Result<bool> {
    builder_with(PreferenceErrors::Return)
}

enum PreferenceErrors {
    Warn,
    Return,
}

impl PreferenceErrors {
    fn finish(self, preferences: io::Result<()>) -> io::Result<bool> {
        if let Err(e) = preferences {
            let message = format!("could not set which builder it uses ({e})");
            if matches!(self, Self::Return) {
                return Err(io::Error::new(e.kind(), message));
            }
            println!("docker build: {message}");
        }
        Ok(true)
    }
}

fn builder_with(preferences: PreferenceErrors) -> io::Result<bool> {
    let Some(docker) = crate::client::docker_cli() else { return Ok(false) };
    // buildx talks to the daemon, and can wait on it for good: give the
    // daemon (just started by the LaunchAgent or systemd) a few seconds, else skip.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !crate::client::alive() {
        if std::time::Instant::now() > deadline {
            return Err(io::Error::other("the Asagiri daemon isn't answering yet"));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let quiet = || std::process::Stdio::null();
    // The bundled CLI needs its context even when plugin discovery was lost.
    #[cfg(target_os = "macos")]
    ensure_context(&docker)?;
    if !Command::new(&docker).args(["buildx", "version"]).stdout(quiet()).stderr(quiet()).status()?.success() {
        println!("docker build: no buildx plugin here, so docker builds with Asagiri's classic builder API (the same BuildKit, run by the daemon)");
        return Ok(false);
    }
    #[cfg(not(target_os = "macos"))]
    ensure_context(&docker)?;
    let native = crate::client::get_background("/info")?["BuilderVersion"] == "2";
    crate::buildwith::places()?.set_builtin(native)?;
    let inspect = Command::new(&docker).args(["buildx", "inspect", BUILDER.get()]).stderr(quiet()).output()?;
    let mut exists = inspect.status.success();
    // Without default-load a docker-container builder keeps what it builds
    // to itself: `docker build -t x .` builds and `docker run x` finds
    // nothing. One made without it is made again; --keep-state keeps its
    // cache volume, which the daemon's builder container reuses.
    if exists && !String::from_utf8_lossy(&inspect.stdout).contains("default-load") {
        exists = !Command::new(&docker).args(["buildx", "rm", "--keep-state", BUILDER.get()]).stdout(quiet()).stderr(quiet()).status()?.success();
    }
    if !exists {
        // buildx create takes the Asagiri context's name; without that context
        // (Linux makes it only in the optional "docker uses Asagiri" step) buildx
        // reads the name as a host and fails on tcp://asagiri:2375.
        let made = Command::new(&docker)
            .args(["buildx", "create", "--name", BUILDER.get(), "--driver", "docker-container", "--driver-opt", "default-load=true", CONTEXT.get()])
            .stdout(quiet())
            .output()?;
        if !made.status.success() {
            return Err(io::Error::other(failure("docker buildx create failed", &made.stderr)));
        }
    }
    // Which builder plain `docker build` uses, Docker's or Asagiri's, as
    // chosen (crate::buildwith): it needs this builder to exist.
    preferences.finish(crate::buildwith::apply())
}

/// The docker context named CONTEXT, pointing at Asagiri's socket, made when
/// missing. It is only made, never made current: which engine plain docker
/// uses stays the user's choice.
/// On Windows setup (asagiri.ps1) makes it on the pipe, but Docker's own
/// configuration can lose it (uninstalling Docker Desktop removes ~/.docker):
/// made again here, as the dashboard does when Asagiri is chosen.
#[cfg(not(unix))]
fn ensure_context(docker: impl AsRef<std::ffi::OsStr>) -> io::Result<()> {
    let docker = docker.as_ref();
    let endpoint = format!("npipe://{}", crate::client::pipe().replace('\\', "/"));
    pipe_context(CONTEXT.get(), &endpoint, |args| {
        let mut command = Command::new(docker);
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        let out = command.args(args).stdin(Stdio::null()).output()?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(io::Error::other(String::from_utf8_lossy(&out.stderr).into_owned()))
        }
    })
}

/// [`ensure_context`] on Windows, with `run` running docker. Each call names
/// the built-in default context: a current context whose metadata is gone
/// would otherwise fail the call before it looks at the store.
#[cfg(any(not(unix), test))]
fn pipe_context(name: &str, endpoint: &str, run: impl Fn(&[&str]) -> io::Result<String>) -> io::Result<()> {
    let inspect = ["--context", "default", "context", "inspect", name, "--format", "{{.Endpoints.docker.Host}}"];
    let host = match run(&inspect) {
        Ok(host) => host,
        Err(_) => {
            let host = format!("host={endpoint}");
            let made = run(&["--context", "default", "context", "create", name, "--description", "Asagiri (WSL2)", "--docker", &host]);
            match made {
                Ok(_) => return Ok(()),
                // Another Docker client may have made it since.
                Err(e) => run(&inspect).map_err(|_| io::Error::other(failure("docker context create failed", e.to_string().as_bytes())))?,
            }
        }
    };
    let host = host.trim();
    if same_pipe(host, endpoint) { Ok(()) } else { Err(io::Error::other(format!("Docker context {name} points to another engine ({host})"))) }
}

/// Docker accepts a local pipe as npipe://./pipe/x or npipe:////./pipe/x,
/// with either slash, in any case.
#[cfg(any(not(unix), test))]
fn same_pipe(host: &str, endpoint: &str) -> bool {
    let path = |s: &str| s.trim().replace('\\', "/").to_ascii_lowercase().strip_prefix("npipe://").map(|p| p.trim_start_matches('/').to_owned());
    path(host).is_some_and(|host| path(endpoint) == Some(host))
}

#[cfg(unix)]
fn ensure_context(docker: impl AsRef<std::ffi::OsStr>) -> io::Result<()> {
    let docker = docker.as_ref();
    let quiet = || std::process::Stdio::null();
    let endpoint = format!("unix://{}", crate::client::socket()?.display());
    let existing = Command::new(docker).args(["context", "inspect", CONTEXT.get(), "--format", "{{.Endpoints.docker.Host}}"]).stderr(quiet()).output()?;
    if existing.status.success() {
        let host = String::from_utf8_lossy(&existing.stdout);
        let host = host.trim();
        let same = host == endpoint || host.strip_prefix("unix://").is_some_and(|path| {
            std::fs::canonicalize(path).is_ok_and(|real| crate::client::socket().and_then(std::fs::canonicalize).is_ok_and(|socket| socket == real))
        });
        return if same { Ok(()) } else { Err(io::Error::other(format!("Docker context {} points to another engine ({host})", CONTEXT.get()))) };
    }
    let host = format!("host={endpoint}");
    let out = Command::new(docker).args(["context", "create", CONTEXT.get(), "--description", "Asagiri", "--docker", &host]).stdout(quiet()).output()?;
    if out.status.success() { Ok(()) } else { Err(io::Error::other(failure("docker context create failed", &out.stderr))) }
}

/// What failed, with the tool's own last error line when it gave one.
fn failure(what: &str, stderr: &[u8]) -> String {
    let err = String::from_utf8_lossy(stderr);
    match err.lines().map(str::trim).filter(|l| !l.is_empty()).last() {
        Some(line) => format!("{what}: {}", line.trim_start_matches("ERROR: ")),
        None => what.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A build already removed (a second click, or several removed at once)
    /// is removed: BuildKit's "lease not found" isn't an error to show. But
    /// BuildKit says the same for a build still running, which stays listed:
    /// that one, or one Asagiri can't list, still says so.
    #[test]
    fn removing_a_build_already_gone_is_done() {
        let lost = r#"lease "ref_b1d0ne": not found"#;
        let answer = |e: &str| Err(io::Error::other(e.to_owned()));
        let gone = || Ok(false);
        assert!(already_gone(answer(lost), "b1d0ne", gone).is_ok(), "removed by the other click");
        assert!(already_gone(Ok(()), "b1d0ne", || -> io::Result<bool> { panic!("no listing when rm worked") }).is_ok());
        assert_eq!(already_gone(answer(lost), "b1d0ne", || Ok(true)).unwrap_err().to_string(), lost, "still running, still there");
        assert_eq!(already_gone(answer(lost), "b1d0ne", || Err(io::Error::other("no builder"))).unwrap_err().to_string(), lost);
        // Another build's lease, or any other failure, still says so.
        assert!(already_gone(answer(r#"lease "ref_0ther1": not found"#), "b1d0ne", gone).is_err());
        let ro = "write /var/lib/buildkit/runc-overlayfs/containerdmeta.db: read-only file system";
        assert_eq!(already_gone(answer(ro), "b1d0ne", gone).unwrap_err().to_string(), ro);
    }

    #[test]
    fn recovery_reports_preference_file_errors_and_can_retry() {
        struct Scratch(std::path::PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
        }
        let dir = std::env::temp_dir().join(format!("asagiri-builder-recovery-{}-{}",
            std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let _scratch = Scratch(dir.clone());
        let p = crate::buildwith::Places {
            docker: dir.join("docker"), buildx: dir.join("docker/buildx"),
            state: dir.join("state/build.json"), builder: "asagiri-build".into(), context: "asagiri".into(),
        };
        std::fs::create_dir_all(p.buildx.join("instances")).unwrap();
        std::fs::create_dir_all(p.state.parent().unwrap()).unwrap();
        std::fs::write(&p.state, br#"{"with":"asagiri","builtin":true}"#).unwrap();
        std::fs::write(p.buildx.join("instances/asagiri-build"), br#"{"Name":"asagiri-build"}"#).unwrap();
        let config = p.docker.join("config.json");
        std::fs::write(&config, b"{invalid config").unwrap();

        // This is the completion branch the real builder registration uses,
        // with a real preference-file error rather than a mocked Err closure.
        let error = PreferenceErrors::Return.finish(p.apply(Some("Docker"))).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains(&config.display().to_string()));
        assert_eq!(std::fs::read(&config).unwrap(), b"{invalid config");
        assert_eq!(p.saved(), Some(crate::buildwith::With::Asagiri));
        // Existing explicit setup still succeeds with its preference warning.
        assert!(PreferenceErrors::Warn.finish(p.apply(Some("Docker"))).unwrap());

        std::fs::write(&config, br#"{"credsStore":"fixture","aliases":{"other":"keep"}}"#).unwrap();
        assert!(PreferenceErrors::Return.finish(p.apply(Some("Docker"))).unwrap());
        assert!(p.taken());
        let restored: Value = serde_json::from_slice(&std::fs::read(&config).unwrap()).unwrap();
        assert_eq!(restored["credsStore"], "fixture");
        assert_eq!(restored["aliases"]["other"], "keep");
        assert_eq!(restored["aliases"]["builder"], "buildx");
    }

    #[test]
    fn pipe_endpoint_spelling_preserves_engine_identity() {
        let local = "npipe:////./pipe/asagiri";
        assert!(same_endpoint(r"NPIPE://\\.\PIPE\Asagiri", local));
        assert!(!same_endpoint(r"npipe://\\.\pipe\docker_engine", local));
        assert!(!same_endpoint("unix:///other.sock", "unix:///Other.sock"));
    }

    #[test]
    fn managed_build_history_appears_once_and_other_existing_builders_stay() {
        let out = [
            json!({"Name": "asagiri", "Driver": "docker", "Nodes": [{"Name": "asagiri", "Endpoint": "asagiri"}]}),
            json!({"Name": "asagiri-build", "Driver": "docker-container", "Nodes": [{"Name": "asagiri-build0", "Endpoint": "asagiri"}]}),
            json!({"Name": "mine", "Driver": "docker-container", "Nodes": [{"Name": "mine0", "Endpoint": "unix:///asagiri.sock"}]}),
            json!({"Name": "not-made", "Driver": "docker-container", "Nodes": [{"Name": "not-made0", "Endpoint": "asagiri"}]}),
            json!({"Name": "other", "Driver": "docker-container", "Nodes": [{"Name": "mine0", "Endpoint": "other-engine"}]}),
        ].iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
        let have = vec!["buildx_buildkit_asagiri-build0".to_owned(), "buildx_buildkit_mine0".to_owned()];
        assert_eq!(history_builders(&out, &have, true, true, "asagiri", "asagiri-build", "unix:///asagiri.sock"), ["asagiri", "mine"]);
        assert_eq!(history_builders(&out, &have, true, false, "asagiri", "asagiri-build", "unix:///asagiri.sock"), ["asagiri-build", "mine"]);
        let implicit = out.lines().filter(|line| !line.contains("asagiri-build")).collect::<Vec<_>>().join("\n");
        assert_eq!(history_builders(&implicit, &have, true, false, "asagiri", "asagiri-build", "unix:///asagiri.sock"), ["asagiri", "mine"]);
        assert!(history_builders(&out, &[], false, true, "asagiri", "asagiri-build", "unix:///asagiri.sock").is_empty());
    }

    #[test]
    fn a_failure_carries_the_tools_last_error_line() {
        assert_eq!(failure("docker buildx create failed", b""), "docker buildx create failed");
        assert_eq!(
            failure("docker buildx create failed", b"Warning: x\nERROR: failed to initialize builder asagiri-build (asagiri-build0): permission denied\n\n"),
            "docker buildx create failed: failed to initialize builder asagiri-build (asagiri-build0): permission denied"
        );
    }

    #[test]
    fn pairs_history_with_layers() {
        let manifest = json!({"layers": [{"size": 4000, "digest": "sha256:a"}, {"size": 100, "digest": "sha256:b"}, {"size": 7, "digest": "sha256:c"}]});
        let config = json!({"architecture": "arm64", "os": "linux", "created": "2026-10-28T02:40:31+01:00", "config": {"Cmd": ["sh"]}, "history": [
            {"created": "2026-04-16T23:53:24Z", "created_by": "ADD rootfs.tar.gz / # buildkit"},
            {"created": "2026-04-16T23:53:24Z", "created_by": "CMD [\"/bin/sh\"]", "empty_layer": true},
            {"created": "2026-10-28T01:40:31Z", "created_by": "COPY /app /app # buildkit"},
            {"created": "2026-04-16T23:53:24Z", "created_by": "COPY old.sh / # buildkit"},
        ]});
        let i = image(&manifest, &config, None);
        assert_eq!(i["platform"], "linux/arm64");
        assert_eq!(i["size"], 4107);
        let l = i["layers"].as_array().unwrap();
        assert_eq!((l[0]["size"].as_u64(), l[0]["base"].as_bool(), l[0]["by"].as_str()), (Some(4000), Some(true), Some("ADD rootfs.tar.gz /")));
        assert_eq!((l[1]["empty"].as_bool(), l[1]["size"].as_u64()), (Some(true), Some(0)));
        assert_eq!((l[2]["size"].as_u64(), l[2]["base"].as_bool()), (Some(100), Some(false)));
        // Old, but after this image's own lines: still its own.
        assert_eq!(l[3]["base"].as_bool(), Some(false));
    }

    #[test]
    fn decodes_base64() {
        assert_eq!(unbase64("YnVpbGRpbmcK"), b"building\n");
        assert_eq!(unbase64("YQ=="), b"a");
        assert_eq!(unbase64("YWI="), b"ab");
    }

    /// Kiri-45: Docker's configuration lost the context (Docker Desktop
    /// uninstalled). Windows makes it again, never makes it current, and
    /// leaves one pointing at another engine alone.
    #[test]
    fn windows_context_is_made_when_missing() {
        use std::cell::RefCell;
        let pipe = "npipe:////./pipe/asagiri";
        let inspect = ["--context", "default", "context", "inspect", "asagiri", "--format", "{{.Endpoints.docker.Host}}"];
        let create = ["--context", "default", "context", "create", "asagiri", "--description", "Asagiri (WSL2)", "--docker", "host=npipe:////./pipe/asagiri"];
        // Missing: made once, on the pipe.
        let calls = RefCell::new(Vec::new());
        pipe_context("asagiri", pipe, |args| {
            calls.borrow_mut().push(args.join(" "));
            if args == inspect { Err(io::Error::other("context \"asagiri\": context not found")) } else { Ok(String::new()) }
        }).unwrap();
        assert_eq!(*calls.borrow(), [inspect.join(" "), create.join(" ")]);
        assert!(calls.borrow().iter().all(|c| !c.contains(" use ")));
        // There, in any spelling of the pipe: nothing made.
        for host in ["npipe:////./pipe/asagiri\n", "npipe://./pipe/asagiri", "npipe:\\\\.\\pipe\\asagiri", "NPIPE:////./PIPE/Asagiri"] {
            pipe_context("asagiri", pipe, |args| { assert_eq!(args, inspect); Ok(host.to_owned()) }).unwrap();
        }
        // Pointing elsewhere: an error naming it, nothing made.
        let err = pipe_context("asagiri", pipe, |args| { assert_eq!(args, inspect); Ok("npipe:////./pipe/docker_engine".to_owned()) }).unwrap_err();
        assert_eq!(err.to_string(), "Docker context asagiri points to another engine (npipe:////./pipe/docker_engine)");
        // Made by another client meanwhile: fine; else create's own words.
        for there in [true, false] {
            let inspected = RefCell::new(0);
            let result = pipe_context("asagiri", pipe, |args| {
                if args == inspect {
                    *inspected.borrow_mut() += 1;
                    return if *inspected.borrow() == 2 && there { Ok(pipe.to_owned()) } else { Err(io::Error::other("not found")) };
                }
                assert_eq!(args, create);
                Err(io::Error::other("ERROR: context \"asagiri\" already exists\n"))
            });
            assert_eq!(*inspected.borrow(), 2);
            if there { result.unwrap() } else { assert_eq!(result.unwrap_err().to_string(), "docker context create failed: context \"asagiri\" already exists") }
        }
    }

    #[test]
    fn same_pipe_needs_the_same_pipe() {
        assert!(same_pipe("npipe://./pipe/asagiri-dev", "npipe:////./pipe/asagiri-dev"));
        assert!(!same_pipe("npipe:////./pipe/asagiri", "npipe:////./pipe/asagiri-dev"));
        assert!(!same_pipe("unix:///var/run/docker.sock", "npipe:////./pipe/asagiri"));
        assert!(!same_pipe("", "npipe:////./pipe/asagiri"));
    }

    #[test]
    fn reads_values_run_together_or_by_line() {
        assert_eq!(values("{\"a\":1}\n{\"a\":2}").len(), 2);
        assert_eq!(values("{\"a\":1}{\"a\":2}").len(), 2);
    }
}

/// An image in a real store:
/// `ASAGIRI_LIVE_IMAGE=name ASAGIRI_DATA_DIR=... cargo test -p asagiri image_layers_live -- --ignored --nocapture`.
/// Not on Windows, where asagiri-win includes this file without `image_layers`.
#[cfg(not(windows))]
#[test]
#[ignore]
fn image_layers_live() {
    let name = std::env::var("ASAGIRI_LIVE_IMAGE").unwrap();
    println!("{}", serde_json::to_string_pretty(&image_layers(&name).unwrap()).unwrap());
}
