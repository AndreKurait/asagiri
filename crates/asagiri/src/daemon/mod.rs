//! `asagiri daemon`: owns the VM and serves the Docker Engine API on a Unix
//! socket. The docker CLI (context `asagiri`), the asagiri CLI and the window are
//! all clients of it.

#[cfg(target_os = "linux")]
pub mod access;
mod accept;
mod address_gap;
mod api;
mod apparmor;
mod balloon;
pub(crate) mod binds;
#[cfg(target_os = "linux")]
mod bindstage;
mod buildcache;
mod buildfetch;
mod buildports;
mod buildssh;
mod caller;
mod connection_limit_value;
mod next_open;
#[cfg(any(target_os = "linux", test))]
mod sudo_uid_value;
#[cfg(target_os = "linux")]
mod wsl_sockets;
mod builder;
mod buildkit;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) mod cgroups;
mod checkpoint_api;
pub(crate) mod cni;
pub(crate) mod containerd;
pub(crate) mod cri;
pub mod dns;
pub mod tls;
pub mod proxy;
mod detach;
pub(crate) mod domains;
pub(crate) mod engine;
mod events;
mod filter;
mod filters;
mod gc;
pub(crate) mod gpu;
pub(crate) mod gpu_bridge;
mod ingest;
mod health;
mod health_transition;
mod hostetc;
// A Windows host's roots, for the engine in WSL.
#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) mod hostroots;
mod hostopts;
pub(crate) mod keeperlink;
pub(crate) mod keepers;
mod spec;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) mod localtime;
pub(crate) mod mirror;
pub(crate) mod http;
mod http_number;
mod storage;
mod treecopy;
mod identity;
mod layer_admission;
mod lifecycle_advance;
mod lifecycle_generation;
mod layer_transfers;
mod logfile;
mod manifests;
mod meta;
mod names;
pub mod pipedial;
mod nativebuild;
#[cfg(target_os = "linux")]
pub(crate) mod netns;
mod network;
#[cfg(target_os = "macos")]
pub(crate) mod nfs;
mod ops;
mod top;
pub mod peer;
pub(crate) mod pool;
pub(crate) mod ports;
mod pulls;
mod registry_mirrors;
mod registry_config;
pub(crate) mod rofs;
mod selinux;
mod swarm;
pub mod time;
#[cfg(target_os = "macos")]
mod usb;
mod vmcpu;
mod vmlink;
pub(crate) mod vmnet;
mod volumes;
mod websocket;
#[cfg(target_os = "macos")]
mod watch;

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::diag;
use connection_limit_value::connection_limit_value;
use next_open::next_open;
#[cfg(any(target_os = "linux", test))]
use sudo_uid_value::sudo_uid_value;

/// `~/.asagiri` (`~/.asagiri-dev` for Asagiri Dev): the daemon's state (the CA key, proxy settings). Always under
/// HOME: `ASAGIRI_SOCKET` may point the socket anywhere, but it must not move
/// private state into a directory another user can prepare.
pub fn state_dir() -> io::Result<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| io::Error::other("HOME is not set"))?;
    Ok(home.join(crate::flavor::STATE.get()))
}

/// Root on Linux uses `/run/asagiri/docker.sock`; other users use their home,
/// `~/.asagiri/run/docker.sock`, beside OrbStack's `~/.orbstack/run/docker.sock`.
/// So does root in WSL: asagiri-win's bridge, and the boot command of an Asagiri
/// already installed there, know the engine by its home socket.
pub fn socket_path() -> io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    // SAFETY: geteuid cannot fail.
    let service = || (unsafe { libc::geteuid() } == 0 && binds::wsl().is_none()).then(crate::client::service_socket);
    #[cfg(not(target_os = "linux"))]
    let service = || None;
    socket_path_for(std::env::var_os("ASAGIRI_SOCKET").as_deref(), service, std::env::var_os("HOME").as_deref())
}

/// [`socket_path`], given `ASAGIRI_SOCKET`, the service socket when the
/// engine is root's Linux service, and HOME.
fn socket_path_for(override_path: Option<&std::ffi::OsStr>, service: impl FnOnce() -> Option<PathBuf>, home: Option<&std::ffi::OsStr>) -> io::Result<PathBuf> {
    if let Some(s) = override_path {
        return Ok(PathBuf::from(s));
    }
    if let Some(service) = service() {
        return Ok(service);
    }
    home_socket_path_for(home)
}

/// Whether Forge (the native builder) is on: the setting, or
/// `ASAGIRI_NATIVE_BUILD`. Nothing starts an `asagiri-forge` worker while not.
pub(crate) fn forge_on() -> bool {
    nativebuild::enabled(None)
}

/// Where a daemon run by this user (not root's Linux service) puts its
/// socket: `~/.asagiri/run/docker.sock`. Only a path: the daemon listens on
/// [`socket_path`] alone.
pub(crate) fn home_socket_path() -> io::Result<PathBuf> {
    home_socket_path_for(std::env::var_os("HOME").as_deref())
}

fn home_socket_path_for(home: Option<&std::ffi::OsStr>) -> io::Result<PathBuf> {
    let home = home.map(PathBuf::from).ok_or_else(|| io::Error::other("HOME is not set"))?;
    Ok(home.join(crate::flavor::STATE.get()).join("run/docker.sock"))
}

/// Whether a root `~/.asagiri/run/docker.sock` may belong to the daemon on
/// `/run/asagiri/docker.sock` (doctor.rs): true when `ASAGIRI_SOCKET` is unset or
/// explicitly set to `/run/asagiri/docker.sock` (as `asagiri.service` sets it),
/// false for custom or test `ASAGIRI_SOCKET` paths. The daemon binds no second
/// home-socket listener of its own (upstream's alias is not taken).
#[cfg(any(unix, test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn allows_home_socket_alias(asagiri_socket: Option<&std::ffi::OsStr>) -> bool {
    asagiri_socket.is_none() || asagiri_socket == Some(std::ffi::OsStr::new("/run/asagiri/docker.sock"))
}

/// Raises the soft open-file limit to the hard one, as Go does for dockerd.
/// launchd starts the daemon with 256, and each relayed connection holds
/// four or five descriptors: a LAN client opening ~60 connections to a
/// published port ran it out, and the daemon fell over with its VM.
pub(crate) fn raise_open_files() {
    // SAFETY: rlimit is plain data; get/setrlimit read and write it.
    unsafe {
        let mut lim: libc::rlimit = std::mem::zeroed();
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut lim) != 0 {
            return;
        }
        // macOS refuses more than OPEN_MAX for the soft limit.
        let want = if cfg!(target_os = "macos") { lim.rlim_max.min(10240) } else { lim.rlim_max };
        if lim.rlim_cur < want {
            lim.rlim_cur = want;
            libc::setrlimit(libc::RLIMIT_NOFILE, &lim);
        }
    }
}

/// `ASAGIRI_MAX_CONNECTIONS` (None: not set) as a limit, or InvalidInput.
fn connection_limit(value: Option<&str>) -> io::Result<usize> {
    connection_limit_value(value.map(str::as_bytes))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "ASAGIRI_MAX_CONNECTIONS must be an integer from 1 to 4096"))
}

/// Whether the daemon serves containerd's API and the CRI (cri.sock, its
/// vsock relay from the VM, the manifest refetch at start): off unless
/// `ASAGIRI_CONTAINERD_API=1`, and always on for a Kubernetes node.
pub(crate) fn containerd_api_enabled() -> bool {
    #[cfg(target_os = "linux")]
    if crate::node::node_mode() {
        return true;
    }
    containerd_api_setting(std::env::var_os("ASAGIRI_CONTAINERD_API").as_deref())
}

/// Only the exact value `1` turns it on, as asagiri-win and the guest's
/// `asagiri.containerd_api=1` read it, so the three never disagree.
fn containerd_api_setting(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| v == "1")
}

/// Whether this engine offers live container checkpoints (experimental): off
/// unless `ASAGIRI_LIVE_CHECKPOINT=1`. While off, the daemon and the guest
/// each refuse every checkpoint operation (docs/checkpoint-handoff.md).
pub(crate) fn live_checkpoint_enabled() -> bool {
    live_checkpoint_setting(std::env::var_os("ASAGIRI_LIVE_CHECKPOINT").as_deref())
}

/// Only the exact value `1`, as the guest's `asagiri.live_checkpoint=1` and
/// the Linux agent's own read of the variable.
fn live_checkpoint_setting(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| v == "1")
}

#[cfg(any(target_os = "linux", test))]
fn ensure_linux_root(euid: u32) -> io::Result<()> {
    if euid != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "on Linux, Asagiri runs containers on this machine's kernel and needs root: run `sudo asagiri host-access $USER` (or `sudo asagiri daemon`)",
        ));
    }
    Ok(())
}

#[cfg(any(target_os = "linux", test))]
fn sudo_uid_from(raw: Option<&std::ffi::OsStr>) -> Option<u32> {
    sudo_uid_value(raw?.as_encoded_bytes())
}

#[cfg(target_os = "linux")]
const RUN_DOCKER_SOCK: &str = "/run/docker.sock";
#[cfg(target_os = "linux")]
const VAR_RUN_DOCKER_SOCK: &str = "/var/run/docker.sock";
#[cfg(target_os = "linux")]
const NO_DOCKER_SOCK_MARKER: &str = "/etc/asagiri/no-docker-sock";

#[cfg(any(target_os = "linux", test))]
fn path_occupied(path: &std::path::Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(_) => true,
        Err(e) => e.kind() != io::ErrorKind::NotFound,
    }
}

/// Best-effort links `/run/docker.sock -> /run/asagiri/docker.sock` when neither
/// `/run/docker.sock` nor `/var/run/docker.sock` exists (no file, socket, or
/// symlink) and `/etc/asagiri/no-docker-sock` is absent (#1131), matching
/// `asagiri.service`'s `ExecStartPost`.
#[cfg(any(target_os = "linux", test))]
fn maybe_link_docker_sock(
    run_link: &std::path::Path,
    var_run_link: &std::path::Path,
    target: &std::path::Path,
    no_sock_marker: &std::path::Path,
) {
    if path_occupied(no_sock_marker) || path_occupied(run_link) || path_occupied(var_run_link) {
        return;
    }
    let _ = std::os::unix::fs::symlink(target, run_link);
}

/// Removes `/run/docker.sock` on clean shutdown only if it still symlinks to
/// `/run/asagiri/docker.sock`, matching `asagiri.service`'s `ExecStopPost`.
#[cfg(any(target_os = "linux", test))]
fn cleanup_docker_sock_symlink(link: &std::path::Path, target: &std::path::Path) {
    if std::fs::read_link(link).ok().as_deref() == Some(target) {
        let _ = std::fs::remove_file(link);
    }
}

pub fn run(_args: &[String]) -> io::Result<()> {
    // On Linux, fail fast before binding any socket when invoked without root
    // (inside a rootless user namespace such as `unshare -r`, geteuid() == 0).
    // SAFETY: geteuid cannot fail.
    #[cfg(target_os = "linux")]
    ensure_linux_root(unsafe { libc::geteuid() })?;
    let configured_limit = std::env::var("ASAGIRI_MAX_CONNECTIONS").map_err(|e| match e {
        std::env::VarError::NotPresent => io::Error::new(io::ErrorKind::NotFound, e),
        _ => io::Error::new(io::ErrorKind::InvalidInput, e),
    });
    let max_open_conns = match configured_limit {
        Ok(value) => connection_limit(Some(&value))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => connection_limit(None)?,
        Err(e) => return Err(e),
    };
    // Each pool ([`host_open_conns`], [`container_open_conns`]) admits this many.
    let _ = MAX_OPEN_CONNS.set(max_open_conns);
    // A cri.toml it cannot read, or a node's unit with controllers in its
    // own cgroup: exit 78, which node.conf keeps systemd from retrying.
    #[cfg(target_os = "linux")]
    if let Err(e) = crate::node::check_at_start() {
        diag::error!("engine did not start", error = &e);
        std::process::exit(crate::node::EX_CONFIG);
    }
    // Piece 3v-1 (design.md K11): in node mode, refuse to start against any
    // live keeper speaking a different KEEPER_PROTOCOL (exit 78 so systemd
    // RestartPreventExitStatus=78 stops retry loops).
    #[cfg(target_os = "linux")]
    if crate::node::node_mode()
        && let Err(mismatch) = keepers::check_all_protocols(&keepers::default_root())
    {
        let msg = mismatch.to_string();
        eprintln!("asagiri: {msg}");
        diag::error!("keeper protocol mismatch", error = &msg);
        std::process::exit(crate::node::EX_CONFIG);
    }
    let t0 = Instant::now();
    raise_open_files();
    asagiri_vmm::set_vmm_config(engine::vm_vmm_config());
    // SIGINT/SIGTERM shut down cleanly: power the guest off, remove the socket.
    // Blocked before anything else starts a thread, so every thread inherits
    // it and one thread waits for them. A thread started before this (the
    // socket group's watcher, on a Linux host) took the signal instead, and
    // the daemon died without a shutdown: the agent was killed with its
    // bridges and nftables table still in place.
    // SAFETY: plain signal-mask calls on a local set.
    let set = unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGINT);
        libc::sigaddset(&mut set, libc::SIGTERM);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        set
    };
    let socket = socket_path()?;
    // Root's socket in the service's directory, which is checked to be
    // root's alone: the one place a group is let in without being named.
    #[cfg(target_os = "linux")]
    // SAFETY: geteuid cannot fail.
    let service = unsafe { libc::geteuid() } == 0 && socket == crate::client::service_socket();
    if let Some(dir) = socket.parent() {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o755).create(dir)?;
        #[cfg(target_os = "linux")]
        if service {
            service_dir(dir)?;
        }
    }
    if UnixStream::connect(&socket).is_ok() {
        // Not an error: launchd (KeepAlive on failure) must not retry it.
        diag::info!("engine already running", socket = socket.display());
        return Ok(());
    }
    let enrich_rofs = |e: io::Error, store_root: Option<&std::path::Path>| -> io::Error {
        if let Some(msg) = rofs::check_daemon_storage(store_root) {
            diag::error!("engine did not start", error = &msg);
            return io::Error::new(e.kind(), msg);
        }
        e
    };
    // Held for the daemon's lifetime: a second daemon that gets here while
    // another is still starting (its socket not yet bound) must not unlink it.
    let Some(_daemon_lock) = acquire_daemon_lock(&socket, DAEMON_LOCK_WAIT).map_err(|e| enrich_rofs(e, None))? else {
        return Ok(());
    };
    let _ = std::fs::remove_file(&socket); // stale, from a daemon that died
    let _ = std::fs::remove_dir(&socket); // empty directory a bind mount of the missing socket left
    #[cfg(target_os = "linux")]
    if rofs::is_wsl()
        && let Err(e) = localtime::ensure_localtime()
    {
        diag::warn!("could not repair /etc/localtime", error = e);
    }
    // On a Linux host the daemon runs as root; `ASAGIRI_SOCKET_GROUP=asagiri`
    // lets that group's users in, as the docker group does for dockerd.
    // Without an explicit group, root's service socket on Linux uses ordinary
    // 0660 Unix group access (`docker`, else `asagiri`, when present), so containerized SDK
    // clients whose numeric uid has no host account can connect via socket gid.
    let access_group = std::env::var_os("ASAGIRI_SOCKET_GROUP");
    let listener = bind_api_socket(&socket, access_group.as_deref(), #[cfg(target_os = "linux")] service).map_err(|e| enrich_rofs(e, None))?;
    #[cfg(target_os = "linux")]
    let gate = socket_gate(&socket, access_group.as_deref())?;
    // `sudo asagiri daemon` without a socket group: the user who ran it may
    // use the engine's sockets too (an access list entry for that uid).
    #[cfg(target_os = "linux")]
    let sudo_uid = if access_group.is_none() { sudo_uid_from(std::env::var_os("SUDO_UID").as_deref()) } else { None };
    #[cfg(target_os = "linux")]
    if let Some(uid) = sudo_uid {
        access::grant_uid(&[socket.as_path()], uid);
    }
    asagiri_image::store::set_error_log(|message| diag::error!("image store", detail = message));
    let observed_root = std::sync::Arc::new(std::sync::Mutex::new(None::<PathBuf>));
    let (root, store) = match store_before_serving(enrich_rofs, observed_root.clone()) {
        Ok(store) => store,
        Err(e) => {
            if let Some(missing) = asagiri_image::storage::unavailable(&e).map(PathBuf::from) {
                return unavailable(listener, socket, set, missing, false, #[cfg(target_os = "linux")] gate);
            }
            // A data folder on a drive that is gone, asleep or waiting for
            // macOS consent does not fail its open(2): it waits in the kernel,
            // and the daemon hung there before it could log or answer (#1369).
            // Serve what Settings -> Storage needs to offer Retry or Reset
            // without touching the potentially blocked filesystem on this thread.
            if e.kind() == io::ErrorKind::TimedOut {
                let folder = observed_root
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone()
                    .or_else(|| std::env::var_os("ASAGIRI_DATA_DIR").map(PathBuf::from))
                    .or_else(|| asagiri_image::Store::os_default_root().ok())
                    .unwrap_or_default();
                diag::error!(
                    "Asagiri's data folder did not answer: the engine waits for it, or for Settings -> Storage",
                    folder = folder.display(),
                    error = e
                );
                return unavailable(listener, socket, set, folder, true, #[cfg(target_os = "linux")] gate);
            }
            return Err(e);
        }
    };
    #[cfg(target_os = "linux")]
    let container_endpoint = {
        let path = caller::container_socket(&socket);
        use std::os::unix::fs::FileTypeExt;
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_socket()) {
            if UnixStream::connect(&path).is_ok() {
                return Err(io::Error::new(io::ErrorKind::AddrInUse, path.display().to_string()));
            }
            std::fs::remove_file(&path)?;
        }
        let _ = std::fs::remove_dir(&path); // empty directory a bind mount of the missing socket left
        if let Some(group) = std::env::var_os("ASAGIRI_CONTAINER_SOCKET_GROUP") {
            // Container identities need not have accounts on the host. This
            // explicit grant uses Unix credentials and leaves the host API's
            // account-based access policy unchanged.
            (bind_api_socket(&path, Some(&group), service).map_err(|e| enrich_rofs(e, None))?, None)
        } else {
            let listener = bind_api_socket(&path, access_group.as_deref(), service).map_err(|e| enrich_rofs(e, None))?;
            (listener, socket_gate(&path, access_group.as_deref())?)
        }
    };
    #[cfg(target_os = "linux")]
    if let Some(uid) = sudo_uid {
        access::grant_uid(&[caller::container_socket(&socket).as_path()], uid);
    }
    registry_config::initialize()?;
    asagiri_image::set_registry_settings_source(registry_config::image_settings);
    if let Some(ref msg) = rofs::check_daemon_storage(Some(&root)) {
        diag::error!("storage filesystem is read-only", detail = msg);
    }
    // Before any container starts (the boot restarts some): on a Linux host
    // with AppArmor, Asagiri's profile is loaded now, once; with SELinux, its
    // policy is detected once. The build image mirror's loopback port is
    // reserved here; it is the listener `builder::watch` opened a moment
    // later anyway.
    #[cfg(target_os = "linux")]
    apparmor::init(&state_dir()?);
    #[cfg(target_os = "linux")]
    selinux::init();
    mirror::init_listener();
    // The userspace NAT (opt-in `ASAGIRI_USERSPACE_NAT`, and the HVF
    // backend's network on Apple silicon) maps the guest gateway to this
    // Mac's loopback: it refuses the container-domain router ports, as the
    // host.docker.internal relay does (ports::host_bound_allowed). Intel Macs
    // run the same userspace NAT, so the hook is installed on every Mac.
    #[cfg(target_os = "macos")]
    asagiri_vmm::usernet::set_gateway_port_refused(domains::routes);
    gpu_bridge::init();
    let engine = engine::Engine::boot(store)
        .map_err(|e| enrich_rofs(e, Some(&root)))
        .inspect_err(|e| diag::error!("engine did not start", error = e))?;
    mirror::start(&engine);
    diag::info!("engine ready", version = env!("CARGO_PKG_VERSION"), ms = t0.elapsed().as_millis(), socket = format!("unix://{}", socket.display()));
    // Settings → Storage moved the data and started this daemon on it.
    storage::after_restart(&engine);
    // Crash files from earlier runs, if the person said they may go.
    diag::report::spawn_crash_sender(Duration::from_secs(30), Some(Duration::from_secs(6 * 3600)));
    // Check for newer releases every 6 hours from the core daemon.
    crate::update::spawn_daemon_recheck();
    // Container files in Finder, at ~/Asagiri. A Linux host has them on its
    // own disk already.
    #[cfg(target_os = "macos")]
    finder(&engine);
    asagiri_image::set_proxy_source(proxy::for_registry);
    // The system's root certificates are read once, here while nothing
    // waits for them, and not by the first pull: asking the macOS keychain
    // about each of its certificates takes a moment (#303). A Linux host
    // reads them from a file, quickly, on first use (`warm_roots_at_start`).
    if warm_roots_at_start() {
        let _ = std::thread::Builder::new().name("asagiri-tls-roots".into()).spawn(|| {
            // In WSL, the Windows roots asagiri-win sent last time (#303).
            #[cfg(target_os = "linux")]
            hostroots::load();
            let _ = asagiri_image::roots::trusted();
        });
    }
    // containerd's API and the CRI, on a socket beside docker.sock, only
    // when switched on ([`containerd_api_enabled`]). The Docker API does not
    // depend on it: if it cannot start, say so and go on.
    #[cfg(target_os = "linux")]
    if crate::node::node_mode()
        && let Err(e) = crate::guest::pin_agent_binary()
    {
        diag::warn!("pinning asagiri-init descriptor", error = e);
    }
    let containerd_api = containerd_api_enabled();
    let ctrd_socket = if !containerd_api {
        None
    } else {
        match containerd::start(engine.clone()) {
            Ok(path) => {
                diag::info!("containerd API", socket = format!("unix://{}", path.display()));
                Some(path)
            }
            Err(e) => {
                diag::warn!("containerd API off", error = e);
                None
            }
        }
    };
    // One collector for Docker's images and containerd's namespaces: a
    // blob a namespace holds outlives Docker's removal of its image.
    engine.store.set_keeper(gc::keeper(&engine));
    gc::start(engine.clone());
    // Images pulled before manifests were kept get theirs in the background
    // (for containerd's API, so only when it is on).
    if containerd_api {
        manifests::start(engine.clone());
    }
    // The managed BuildKit stops itself when builds have been idle a while.
    builder::watch(engine.clone());
    // What builds of an engine that stopped mid-build left (spools, staged
    // binds, downloads), before anything else is built.
    nativebuild::sweep_at_start();
    // Sweep orphaned host blobs (e.g. from a crash during rmi) in the background
    // so `engine ready` is never delayed.
    {
        let prune_engine = engine.clone();
        let _ = std::thread::Builder::new().name("asagiri-blob-prune".into()).spawn(move || {
            let _ = prune_engine.prune_blobs();
        });
    }
    // A Kubernetes node the engine restarted gets its kubectl context.
    crate::k8s::sync_at_start();
    // Log the daemon's proxy.json path and active proxy (and any problems in it)
    // so `systemctl restart asagiri` / `journalctl -u asagiri` shows what is in use.
    proxy::log_startup();
    // Asagiri Dev leaves *.asagiri.local and ports 80 and 443 to the installed
    // Asagiri, unless given ports of its own (Settings → Domains, or
    // ASAGIRI_HTTP_PORT and ASAGIRI_HTTPS_PORT).
    let routers = !crate::flavor::dev() || domains::own_ports();
    if crate::flavor::dev() {
        if !routers {
            diag::info!(format!("{}: container domains off (ports in Settings → Domains turn them on)", crate::flavor::APP));
        }
    } else if let Err(e) = dns::start() {
        diag::warn!("*.asagiri.local off", error = e);
    }
    if routers {
        match domains::start_tls(engine.clone()) {
            Ok(port) => diag::info!("HTTPS for container domains", port = port, trusted = tls::trusted()),
            Err(e) => diag::warn!("HTTPS for container domains off", error = e),
        }
        match domains::start(engine.clone()) {
            Ok(port) => diag::info!(format!(
                "container domains on http://<name>.{}{}",
                if dns::installed() { "asagiri.local" } else { "asagiri.localhost" },
                if port == 80 { String::new() } else { format!(":{port}") }
            )),
            Err(e) => diag::warn!("container domains off", error = e),
        }
    }

    #[cfg(target_os = "linux")]
    let manage_docker_sock = std::env::var_os("ASAGIRI_SOCKET").is_none() && socket == std::path::Path::new(crate::client::SERVICE_SOCKET);
    #[cfg(target_os = "linux")]
    if manage_docker_sock {
        maybe_link_docker_sock(
            std::path::Path::new(RUN_DOCKER_SOCK),
            std::path::Path::new(VAR_RUN_DOCKER_SOCK),
            std::path::Path::new(crate::client::SERVICE_SOCKET),
            std::path::Path::new(NO_DOCKER_SOCK_MARKER),
        );
    }

    watch_own_app(
        engine.clone(),
        socket.clone(),
        #[cfg(target_os = "linux")]
        manage_docker_sock,
    );

    #[cfg(target_os = "linux")]
    if binds::wsl().is_some() { wsl_sockets::initialize(engine.clone(), max_open_conns); }
    let on_signal = engine.clone();
    let sock = socket.clone();
    let (cancel_accept, cancelled) = std::sync::mpsc::channel();
    #[cfg(target_os = "linux")]
    let (cancel_container, container_cancelled) = std::sync::mpsc::channel();
    let signals = std::thread::Builder::new().name("asagiri-signals".into()).spawn(move || {
        let mut sig = 0;
        // SAFETY: waits on the blocked set; writes the signal number to `sig`.
        unsafe { libc::sigwait(&set, &mut sig) };
        diag::info!("engine shutting down", signal = sig);
        let _ = cancel_accept.send(());
        #[cfg(target_os = "linux")]
        {
            let _ = cancel_container.send(());
            let _ = std::fs::remove_file(caller::container_socket(&sock));
        }
        #[cfg(target_os = "macos")]
        nfs::unmount();
        #[cfg(target_os = "linux")]
        if manage_docker_sock {
            cleanup_docker_sock_symlink(std::path::Path::new(RUN_DOCKER_SOCK), std::path::Path::new(crate::client::SERVICE_SOCKET));
        }
        let _ = std::fs::remove_file(&sock);
        #[cfg(target_os = "linux")]
        wsl_sockets::cleanup();
        crate::forge_mgr::shutdown_worker();
        gpu_bridge::shutdown();
        if let Some(s) = &ctrd_socket {
            let _ = std::fs::remove_file(s);
        }
        #[cfg(target_os = "linux")]
        if crate::node::node_mode() {
            on_signal.detach();
        } else {
            on_signal.shutdown();
        }
        #[cfg(not(target_os = "linux"))]
        on_signal.shutdown();
        // Give the guest a moment to power off before the VM is released.
        std::thread::sleep(std::time::Duration::from_millis(50));
        std::process::exit(0);
    })?;

    #[cfg(target_os = "linux")]
    {
        let engine = engine.clone();
        std::thread::Builder::new().name("asagiri-container-api".into()).spawn(move || {
            let container_engine = Some(engine.clone());
            serve_listener(container_endpoint.0, move |conn| api::serve_as(conn, engine.clone(), caller::Caller::Container), container_endpoint.1, container_engine, container_cancelled, container_open_conns().clone());
        })?;
    }
    serve_listener(listener, move |conn| api::serve_as(conn, engine.clone(), caller::Caller::Host), #[cfg(target_os = "linux")] gate, #[cfg(target_os = "linux")] None, cancelled, host_open_conns().clone());
    // Cancellation must not let the main thread exit before guest shutdown.
    let _ = signals.join();
    Ok(())
}

/// Whether the daemon reads the trusted roots as it starts. On a Mac,
/// asking the keychain about each certificate takes a moment; in WSL, the
/// Windows roots kept from last time must be in place before any client
/// uses them. A Linux host's roots are a file read, and only the clients
/// built on Asagiri's list (not the registry's, on the platform verifier)
/// use them: read on first use, they stay out of the daemon's memory
/// (about 2 MiB parsed) until one does.
fn warm_roots_at_start() -> bool {
    #[cfg(target_os = "linux")]
    return hostroots::in_wsl();
    #[cfg(not(target_os = "linux"))]
    true
}

#[cfg(target_os = "linux")]
fn socket_gate(socket: &std::path::Path, access_group: Option<&std::ffi::OsStr>) -> io::Result<Option<std::sync::Arc<access::Gate>>> {
    Ok(match access_group {
        Some(group) => {
            let gate = access::Gate::new(&[socket], group)?;
            match gate.grant() {
                Ok(n) => diag::info!("socket access list written", members = n),
                Err(e) => diag::warn!("socket access list not written: new members sign in again first", error = e),
            }
            gate.clone().watch()?;
            Some(gate)
        }
        None => None,
    })
}

fn bind_api_socket(socket: &std::path::Path, access_group: Option<&std::ffi::OsStr>, #[cfg(target_os = "linux")] service: bool) -> io::Result<UnixListener> {
    // The owner's alone from the moment it exists, whatever umask the daemon
    // was started with; a group is let in below, once it is known which.
    // SAFETY: umask cannot fail, and is put back at once.
    let umask = unsafe { libc::umask(0o177) };
    let listener = UnixListener::bind(socket);
    // SAFETY: as above.
    unsafe { libc::umask(umask) };
    let listener = listener?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))?;
    // An explicit group keeps Asagiri's managed membership policy. Without one,
    // root's service socket on Linux uses ordinary Unix group access, like
    // dockerd: container users need not exist in the host's account
    // database. A socket anywhere else stays the owner's.
    if let Some(group) = access_group {
        socket_group(socket, group)?;
    }
    #[cfg(target_os = "linux")]
    if access_group.is_none() && service {
        default_socket_access(socket)?;
    }
    Ok(listener)
}

/// Serves each connection `listener` takes, on a thread of its own, while
/// `cap` has room. `container_engine` marks the listener containers are
/// given: its gate also admits clients inside a running container.
fn serve_listener(
    listener: UnixListener,
    serve: impl Fn(UnixStream) -> io::Result<()> + Send + Sync + 'static,
    #[cfg(target_os = "linux")] gate: Option<std::sync::Arc<access::Gate>>,
    #[cfg(target_os = "linux")] container_engine: Option<std::sync::Arc<engine::Engine>>,
    cancelled: std::sync::mpsc::Receiver<()>,
    cap: std::sync::Arc<ConnCap>,
) {
    let serve = std::sync::Arc::new(serve);
    let mut accepting = accept::Retry::new(cancelled);
    while let Some((conn, _)) = accepting.next(|| listener.accept()) {
        let serve = serve.clone();
        serve_connection_in(
            conn,
            move |conn| serve(conn),
            #[cfg(target_os = "linux")]
            &gate,
            #[cfg(target_os = "linux")]
            &container_engine,
            &cap,
        );
    }
}

#[cfg(target_os = "linux")]
#[cfg(test)]
fn admit_connection(gate: &Option<std::sync::Arc<access::Gate>>, conn: &UnixStream) -> Result<Option<access::Seat>, ()> {
    admit_connection_for(gate, conn, None, &None)
}

/// The gate's check of a new connection: `Err` refused (and logged), `Ok(None)`
/// when no group gates the socket and the kernel's mode check was the check.
#[cfg(target_os = "linux")]
fn admit_connection_for(
    gate: &Option<std::sync::Arc<access::Gate>>,
    conn: &UnixStream,
    pinned: Option<access::PinnedPeer>,
    container_engine: &Option<std::sync::Arc<engine::Engine>>,
) -> Result<Option<access::Seat>, ()> {
    match gate {
        Some(gate) => {
            let seat = match container_engine {
                Some(eng) => gate.admit_container(conn, pinned, |cg| eng.has_running_container_cgroup(cg)),
                None => gate.admit(conn),
            };
            seat.map(Some).ok_or(())
        }
        None => Ok(None),
    }
}

/// `ASAGIRI_MAX_CONNECTIONS` ([`connection_limit`]), set once when the
/// daemon starts: how many concurrent client connections each pool admits.
static MAX_OPEN_CONNS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

fn configured_open_conns() -> usize {
    *MAX_OPEN_CONNS.get_or_init(|| connection_limit(None).expect("the default connection limit is valid"))
}

/// Shared cap on concurrent client connections. Each accepted connection holds
/// a [`ConnPermit`] until its handler exits (or until dropped if thread
/// creation fails), so slots are never leaked.
pub(super) struct ConnCap {
    open: std::sync::atomic::AtomicUsize,
    limit: usize,
    pool: &'static str,
    last_warn: std::sync::Mutex<Option<Instant>>,
}

pub(super) struct ConnPermit(std::sync::Arc<ConnCap>);

impl Drop for ConnPermit {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}

impl ConnCap {
    fn new(pool: &'static str, limit: usize) -> Self {
        ConnCap {
            open: std::sync::atomic::AtomicUsize::new(0),
            limit,
            pool,
            last_warn: std::sync::Mutex::new(None),
        }
    }

    fn try_acquire(self: &std::sync::Arc<Self>) -> Option<ConnPermit> {
        self.open
            .try_update(
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
                |n| next_open(n, self.limit),
            )
            .ok()
            .map(|_| ConnPermit(self.clone()))
    }

    fn warn_full(&self) {
        let mut last = self.last_warn.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if last.is_none_or(|t| t.elapsed() >= Duration::from_secs(5)) {
            *last = Some(Instant::now());
            diag::warn!("too many open connections; the new one was not served", pool = self.pool, limit = self.limit);
        }
    }

    #[cfg(test)]
    pub(super) fn open(&self) -> usize {
        self.open.load(std::sync::atomic::Ordering::Acquire)
    }

    #[cfg(test)]
    pub(super) fn for_test(limit: usize) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self::new("test", limit))
    }

    #[cfg(test)]
    pub(super) fn try_acquire_for_test(self: &std::sync::Arc<Self>) -> Option<ConnPermit> {
        self.try_acquire()
    }
}

/// Host and WSL callers' connections, kept apart from
/// [`container_open_conns`] so a container mounting `/var/run/docker.sock`
/// can never starve the window's `/events`, `docker ps`, `exec`, or
/// `asagiri stop`.
fn host_open_conns() -> &'static std::sync::Arc<ConnCap> {
    static HOST_OPEN_CONNS: std::sync::OnceLock<std::sync::Arc<ConnCap>> = std::sync::OnceLock::new();
    HOST_OPEN_CONNS.get_or_init(|| std::sync::Arc::new(ConnCap::new("host", configured_open_conns())))
}

/// Connections from containers mounting the engine socket
/// (`docker.container.sock` on Linux and the guest vsock relay in
/// `ports::serve_engine_api` on macOS).
fn container_open_conns() -> &'static std::sync::Arc<ConnCap> {
    static CONTAINER_OPEN_CONNS: std::sync::OnceLock<std::sync::Arc<ConnCap>> = std::sync::OnceLock::new();
    CONTAINER_OPEN_CONNS.get_or_init(|| std::sync::Arc::new(ConnCap::new("container", configured_open_conns())))
}

#[cfg(test)]
fn open_conns_for(who: &caller::Caller) -> &'static std::sync::Arc<ConnCap> {
    match who {
        caller::Caller::Container => container_open_conns(),
        caller::Caller::Host | caller::Caller::Wsl(_) => host_open_conns(),
    }
}

fn try_acquire_from(cap: &std::sync::Arc<ConnCap>) -> Option<ConnPermit> {
    let permit = cap.try_acquire();
    if permit.is_none() {
        cap.warn_full();
    }
    permit
}

#[cfg(test)]
pub(super) fn try_acquire_host_conn() -> Option<ConnPermit> {
    try_acquire_from(host_open_conns())
}

pub(super) fn try_acquire_container_conn() -> Option<ConnPermit> {
    try_acquire_from(container_open_conns())
}

/// One host or WSL connection, served on a thread of its own while the
/// host pool has room. `max_open_conns` is the configured limit the pool
/// was sized with ([`configured_open_conns`]).
#[cfg(target_os = "linux")]
fn serve_connection(conn: UnixStream, serve: impl FnOnce(UnixStream) -> io::Result<()> + Send + 'static, #[cfg(target_os = "linux")] gate: &Option<std::sync::Arc<access::Gate>>, max_open_conns: usize) {
    debug_assert_eq!(max_open_conns, host_open_conns().limit);
    serve_connection_in(
        conn,
        serve,
        #[cfg(target_os = "linux")]
        gate,
        #[cfg(target_os = "linux")]
        &None,
        host_open_conns(),
    );
}

fn serve_connection_in(
    conn: UnixStream,
    serve: impl FnOnce(UnixStream) -> io::Result<()> + Send + 'static,
    #[cfg(target_os = "linux")] gate: &Option<std::sync::Arc<access::Gate>>,
    #[cfg(target_os = "linux")] container_engine: &Option<std::sync::Arc<engine::Engine>>,
    cap: &std::sync::Arc<ConnCap>,
) {
    // One thread per connection, and a connection costs nothing to open:
    // cap the open ones, so a local flood cannot pile up threads without
    // bound. Reads are bounded in `api::serve` too.
    // Own the slot before spawning: a failed spawn drops its closure too.
    let Some(permit) = try_acquire_from(cap) else {
        return;
    };
    // Capture `/proc/<pid>` credentials + cgroup synchronously at `accept()`
    // before spawning `asagiri-api`, preventing short-lived client exit races
    // and PID-reuse TOCTOU (#127).
    #[cfg(target_os = "linux")]
    let pinned = if gate.is_some() && container_engine.is_some() {
        access::PinnedPeer::capture(&conn)
    } else {
        None
    };
    #[cfg(target_os = "linux")]
    let gate = gate.clone();
    #[cfg(target_os = "linux")]
    let container_engine = container_engine.clone();
    let spawned = std::thread::Builder::new().name("asagiri-api".into()).spawn(move || {
        let _permit = permit;
        // Checked here, not in the accept loop: a slow user lookup holds up
        // this connection only.
        #[cfg(target_os = "linux")]
        let Ok(_seat) = admit_connection_for(&gate, &conn, pinned, &container_engine) else {
            return;
        };
        let _ = serve(conn);
    });
    if let Err(e) = spawned {
        diag::error!("cannot start a connection thread", error = e);
    }
}

/// How long the image store may take to open and answer a read-only index
/// probe at start-up before the daemon serves the unavailable page instead.
/// Generous for a real store on a slow drive; an open(2) stuck in the kernel
/// never finishes by itself (#1369).
pub(super) const STORE_OPEN_TIMEOUT: Duration = Duration::from_secs(15);

/// Non-mutating read probe of the store's `images.json`: exercises the exact
/// `File::open` / `read` path that hangs under a blocked volume or macOS TCC
/// wait (#1369) without acquiring `INDEX_LOCK` or rewriting a corrupt index.
fn probe_store_index(root: &std::path::Path) -> io::Result<()> {
    match std::fs::read(root.join("images.json")) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Opens the image store and runs its start-up check, returning it with its
/// root.
///
/// The fast, non-mutating part (resolving the root, opening the store, and
/// reading `images.json`) runs on a worker thread bounded by
/// [`STORE_OPEN_TIMEOUT`] so an `open(2)` stuck in the kernel on an external
/// drive or macOS consent wait drops to the unavailable page instead of
/// hanging silently (#1369). `Store::check()` runs only after that probe
/// succeeds, unbounded, so a detached check can never mutate the store while
/// Retry or Reset is offered.
fn store_before_serving(
    enrich_rofs: impl Fn(io::Error, Option<&std::path::Path>) -> io::Error + Send + 'static,
    observed_root: std::sync::Arc<std::sync::Mutex<Option<PathBuf>>>,
) -> io::Result<(PathBuf, asagiri_image::Store)> {
    let (root, store) = wait_bounded(STORE_OPEN_TIMEOUT, move || {
        // Record the candidate data folder before `Store::default_root()` stats
        // any custom-storage marker on an external volume, so a timeout during
        // marker lookup still reports the exact chosen path (#1369).
        if let Some(env_dir) = std::env::var_os("ASAGIRI_DATA_DIR") {
            *observed_root.lock().unwrap_or_else(|p| p.into_inner()) = Some(PathBuf::from(env_dir));
        } else if let Ok(Some(choice)) = asagiri_image::storage::read() {
            *observed_root.lock().unwrap_or_else(|p| p.into_inner()) = Some(choice.path);
        } else if let Ok(default) = asagiri_image::Store::os_default_root() {
            *observed_root.lock().unwrap_or_else(|p| p.into_inner()) = Some(default);
        }
        let root = asagiri_image::Store::default_root()?;
        *observed_root.lock().unwrap_or_else(|p| p.into_inner()) = Some(root.clone());
        let store = asagiri_image::Store::open(&root).map_err(|e| enrich_rofs(e, Some(&root)))?;
        // A hung open(2)/read(2) on an external volume blocks this worker until
        // `wait_bounded` times out (#1369), and a filesystem-returned ETIMEDOUT
        // routes to the same timed-out recovery page; other immediate errors
        // (such as permission denial) stay non-fatal warnings like `Store::check`.
        if let Err(e) = probe_store_index(&root) {
            if e.kind() == io::ErrorKind::TimedOut {
                return Err(e);
            }
            diag::warn!(
                "image store index probe failed",
                folder = root.display(),
                error = enrich_rofs(e, Some(&root))
            );
        }
        Ok((root, store))
    })?;
    // With the native builder switched on, the store's checks are on from
    // the start, and what a crash, a kill or a full disk left half-written
    // goes before anything can use it (`Store::check` says exactly what it
    // deletes). Switched off, start-up is what it was before the builder.
    if nativebuild::enabled(None) {
        store.use_native_checks();
        let checked = Instant::now();
        match store.check() {
            Ok(repairs) => diag::info!("image store checked", ms = checked.elapsed().as_millis(), repairs = repairs.len()),
            Err(e) => diag::warn!("image store not checked", error = e),
        }
    }
    Ok((root, store))
}

/// Runs `wait` on a dedicated thread and returns `io::ErrorKind::TimedOut` if
/// `timeout` elapses before it finishes, or `io::ErrorKind::Other` if the
/// worker panics (#1369).
pub(super) fn wait_bounded<T: Send + 'static>(timeout: Duration, wait: impl FnOnce() -> io::Result<T> + Send + 'static) -> io::Result<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("asagiri-startup".into()).spawn(move || {
        let _ = tx.send(wait());
    })?;
    match rx.recv_timeout(timeout) {
        Ok(res) => res,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            Err(io::Error::new(io::ErrorKind::TimedOut, format!("no answer in {} s", timeout.as_secs())))
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            Err(io::Error::other("image store startup probe failed"))
        }
    }
}

/// The data folder chosen in Settings → Storage isn't there (its drive
/// isn't connected), or did not answer within [`STORE_OPEN_TIMEOUT`]
/// (`timed_out`): no empty store is made in its place, and the daemon
/// stays up rather than exiting (launchd and systemd would only start it
/// again and again), answering what Settings → Storage needs to say so
/// and offer Retry or Reset to default (storage::serve_unavailable,
/// storage::serve_timed_out).
fn unavailable(
    listener: UnixListener,
    socket: PathBuf,
    set: libc::sigset_t,
    missing: PathBuf,
    timed_out: bool,
    #[cfg(target_os = "linux")] gate: Option<std::sync::Arc<access::Gate>>,
) -> io::Result<()> {
    diag::warn!("waiting for storage drive", folder = missing.display());
    let (cancel, cancelled) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("asagiri-signals".into()).spawn(move || {
        let mut sig = 0;
        // SAFETY: the set contains signals blocked before the listener started.
        unsafe { libc::sigwait(&set, &mut sig) };
        let _ = std::fs::remove_file(socket);
        let _ = cancel.send(());
        std::process::exit(0);
    })?;
    let serve = move |conn: UnixStream| if timed_out { storage::serve_timed_out(conn, &missing) } else { storage::serve_unavailable(conn, &missing) };
    serve_listener(listener, serve, #[cfg(target_os = "linux")] gate, #[cfg(target_os = "linux")] None, cancelled, host_open_conns().clone());
    Ok(())
}

/// When the app this daemon runs from is deleted (appwatch.rs): docker
/// build handed back (buildwith.rs: what was there before; the choice
/// stays, so the app taken up again takes it again), and the engine stops.
fn watch_own_app(
    engine: std::sync::Arc<engine::Engine>,
    socket: std::path::PathBuf,
    #[cfg(target_os = "linux")] manage_docker_sock: bool,
) {
    crate::appwatch::watch(move |exe| {
        diag::error!("the app this engine runs from was deleted; stopping and handing docker build back", path = exe.display());
        if let Err(e) = crate::buildwith::places().and_then(|p| p.give_back()) {
            diag::warn!("docker build not handed back", error = e);
        }
        #[cfg(target_os = "macos")]
        nfs::unmount();
        #[cfg(target_os = "linux")]
        if manage_docker_sock {
            cleanup_docker_sock_symlink(std::path::Path::new(RUN_DOCKER_SOCK), std::path::Path::new(crate::client::SERVICE_SOCKET));
        }
        let _ = std::fs::remove_file(&socket);
        #[cfg(target_os = "linux")]
        let _ = std::fs::remove_file(caller::container_socket(&socket));
        #[cfg(target_os = "linux")]
        wsl_sockets::cleanup();
        engine.shutdown();
        std::thread::sleep(Duration::from_millis(50));
        // 0: launchd restarts the engine on failure only, and there is
        // nothing left to restart.
        std::process::exit(0);
    });
}

/// Serves container files over NFS and mounts them at ~/Asagiri.
/// ASAGIRI_NO_FINDER=1 skips the mount.
#[cfg(target_os = "macos")]
fn finder(engine: &std::sync::Arc<engine::Engine>) {
    match nfs::start(engine.clone()) {
        Ok(socket) if std::env::var_os("ASAGIRI_NO_FINDER").is_none() => match nfs::mount(&socket) {
            Ok(dir) => diag::info!("container files in Finder", at = dir.display()),
            Err(e) => diag::warn!("Finder mount failed", error = e, nfs = socket.display()),
        },
        Ok(socket) => diag::info!("container files over NFS", at = socket.display()),
        Err(e) => diag::warn!("container files off", error = e),
    }
}

const DAEMON_LOCK_WAIT: Duration = Duration::from_secs(2);

pub(crate) struct DaemonLock(std::fs::File);

impl Drop for DaemonLock {
    fn drop(&mut self) {
        use std::os::fd::AsRawFd;
        // SAFETY: releasing the exclusive flock on our own open descriptor before close.
        unsafe {
            libc::flock(self.0.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

/// Exclusive lock file beside `socket` (`<socket_dir>/daemon.lock`), held for
/// the lifetime of `asagiri daemon` so a second daemon never unlinks `docker.sock`
/// or opens `vm/data.img` while another daemon is starting or running.
pub(crate) fn daemon_lock_path(socket: &std::path::Path) -> PathBuf {
    socket.with_file_name("daemon.lock")
}

/// Acquires an exclusive `flock(LOCK_EX | LOCK_NB)` on `<socket_dir>/daemon.lock`
/// (`0600`), waiting up to `wait` in case a retiring daemon is mid-exit after
/// `SIGTERM`. Returns `Ok(None)` without touching `socket` when another daemon
/// still holds the lock.
pub(crate) fn acquire_daemon_lock(socket: &std::path::Path, wait: Duration) -> io::Result<Option<DaemonLock>> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;

    if let Some(dir) = socket.parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir)?;
        if dir == std::path::Path::new("/run/asagiri") {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    let lock_path = daemon_lock_path(socket);
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&lock_path)?;
    let _ = std::fs::set_permissions(&lock_path, std::fs::Permissions::from_mode(0o600));

    let deadline = Instant::now() + wait;
    let mut backoff = Duration::from_millis(10);
    loop {
        // SAFETY: non-blocking exclusive flock on an open descriptor we own.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(Some(DaemonLock(file)));
        }
        let err = io::Error::last_os_error();
        if !matches!(err.raw_os_error(), Some(libc::EWOULDBLOCK | libc::EINTR)) {
            return Err(err);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            diag::info!("another asagiri daemon is already running or starting", socket = socket.display(), lock = lock_path.display());
            return Ok(None);
        }
        std::thread::sleep(left.min(backoff));
        backoff = (backoff * 2).min(Duration::from_millis(50));
    }
}

/// Whether `daemon.lock` beside `socket` is currently held by a running or
/// starting `asagiri daemon` (`flock(LOCK_EX | LOCK_NB)` returns `EWOULDBLOCK`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn is_daemon_locked(socket: &std::path::Path) -> bool {
    use std::os::fd::AsRawFd;

    let lock_path = daemon_lock_path(socket);
    let Ok(file) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&lock_path)
        .or_else(|_| std::fs::File::open(&lock_path))
    else {
        return false;
    };
    // SAFETY: non-blocking flock probe on a short-lived descriptor we own.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        // SAFETY: release our probe lock immediately before closing `file`.
        unsafe {
            libc::flock(file.as_raw_fd(), libc::LOCK_UN);
        }
        false
    } else {
        matches!(io::Error::last_os_error().raw_os_error(), Some(libc::EWOULDBLOCK | libc::EINTR))
    }
}

/// The directory of root's service socket must be root's own, and not a
/// link to somewhere else: the socket made in it is opened to a group.
#[cfg(target_os = "linux")]
fn service_dir(dir: &std::path::Path) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::symlink_metadata(dir)?;
    if !meta.is_dir() || meta.uid() != 0 {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("{} must be a root-owned directory, not a symlink", dir.display())));
    }
    // The socket enforces group access; a restrictive service umask
    // must not prevent that group from reaching it.
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755))
}

/// Docker's permissions for the service socket of a root-run Linux daemon:
/// 0660 root:docker, else root:asagiri, or root:root where there is neither
/// group. A lookup that fails is not a missing group: the daemon doesn't start.
#[cfg(target_os = "linux")]
fn default_socket_access(socket: &std::path::Path) -> io::Result<()> {
    // Root's group by number, and before the mode: the socket was made with
    // the group the daemon ran with, which need not be root's.
    default_socket_access_with(socket, group_id, |socket, gid| std::os::unix::fs::lchown(socket, Some(0), Some(gid)))
}

/// [`default_socket_access`], given the group lookup and the change of
/// owner (to root and the given group).
#[cfg(target_os = "linux")]
fn default_socket_access_with(
    socket: &std::path::Path,
    mut lookup_gid: impl FnMut(&std::ffi::OsStr) -> io::Result<Option<u32>>,
    mut chown: impl FnMut(&std::path::Path, u32) -> io::Result<()>,
) -> io::Result<()> {
    // `docker` first, as dockerd; else Asagiri's own `asagiri` group.
    let mut group = "docker";
    let mut found = lookup_gid(std::ffi::OsStr::new(group))?;
    if found.is_none() {
        group = "asagiri";
        found = lookup_gid(std::ffi::OsStr::new(group))?;
    }
    let gid = match found {
        Some(gid) => match chown(socket, gid) {
            Ok(()) => Some(gid),
            // In a user namespace that does not map the host's group gid,
            // chown returns EINVAL: root's group, as without such a group.
            Err(e) if e.raw_os_error() == Some(libc::EINVAL) => None,
            Err(e) => return Err(e),
        },
        None => None,
    };
    if gid.is_none() {
        chown(socket, 0)?;
    }
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o660))?;
    match (gid, found) {
        (Some(gid), _) => diag::info!("socket access", group = group, gid = gid),
        (None, Some(unmapped)) => diag::warn!("socket group not mapped in this user namespace: socket access is for root's group", gid = 0, group = group, group_gid = unmapped),
        // Minimal Linux installations may have neither group.
        (None, None) => diag::warn!("no docker or asagiri group: socket access is for root's group", gid = 0),
    }
    Ok(())
}

/// Gives `group` read-write access to the socket.
fn socket_group(socket: &std::path::Path, group: &std::ffi::OsStr) -> io::Result<()> {
    let gid = group_id(group)?.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no group {}", group.to_string_lossy())))?;
    std::os::unix::fs::chown(socket, None, Some(gid))?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o660))?;
    diag::info!("socket access", group = group.to_string_lossy(), gid = gid);
    Ok(())
}

/// A group's id, `None` when there is no such group. A lookup that fails
/// (a directory service that is down) is an error, not a missing group.
fn group_id(group: &std::ffi::OsStr) -> io::Result<Option<u32>> {
    let name = std::ffi::CString::new(std::os::unix::ffi::OsStrExt::as_bytes(group)).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut size = 1024;
    loop {
        let mut buf: Vec<libc::c_char> = vec![0; size];
        // SAFETY: group is plain data; all-zero is a valid value.
        let mut rec: libc::group = unsafe { std::mem::zeroed() };
        let mut out: *mut libc::group = std::ptr::null_mut();
        // SAFETY: getgrnam_r with a valid C string, a group record and a buffer of the stated size.
        match unsafe { libc::getgrnam_r(name.as_ptr(), &mut rec, buf.as_mut_ptr(), buf.len(), &mut out) } {
            0 if out.is_null() => return Ok(None),
            0 => return Ok(Some(rec.gr_gid)),
            // A group of many members needs a larger buffer.
            libc::ERANGE if size < 1 << 28 => size *= 2,
            libc::ENOENT | libc::ESRCH => return Ok(None),
            e => {
                let e = io::Error::from_raw_os_error(e);
                return Err(io::Error::new(e.kind(), format!("looking up group {}: {e}", group.to_string_lossy())));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;
    use std::io::{Read, Write};

    #[test]
    fn a_missing_group_is_not_a_failed_lookup() {
        assert_eq!(group_id(std::ffi::OsStr::new("asagiri-no-such-group")).unwrap(), None);
        assert_eq!(group_id(std::ffi::OsStr::new("a\0b")).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        // SAFETY: getegid cannot fail; getgrgid's record is read at once.
        let own = unsafe {
            let g = libc::getgrgid(libc::getegid());
            (!g.is_null()).then(|| std::ffi::CStr::from_ptr((*g).gr_name).to_owned())
        };
        if let Some(own) = own {
            let name = std::ffi::OsStr::new(own.to_str().unwrap());
            // SAFETY: getegid cannot fail.
            assert_eq!(group_id(name).unwrap(), Some(unsafe { libc::getegid() }));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn root_listens_where_clients_look_for_the_service() {
        assert_eq!(crate::client::service_socket(), std::path::Path::new(crate::client::SERVICE_SOCKET));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_service_directory_is_roots_and_not_a_link() {
        use std::os::unix::fs::MetadataExt;
        let base = std::env::temp_dir().join(format!("asagiri-socket-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (real, link) = (base.join("real"), base.join("link"));
        std::fs::create_dir_all(&real).unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        // A link is refused, and what it leads to is left as it was.
        assert_eq!(service_dir(&link).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(std::fs::metadata(&real).unwrap().mode() & 0o777, 0o700);
        // SAFETY: geteuid cannot fail.
        if unsafe { libc::geteuid() } == 0 {
            service_dir(&real).unwrap();
            assert_eq!(std::fs::metadata(&real).unwrap().mode() & 0o777, 0o755);
            std::os::unix::fs::chown(&real, Some(4242), None).unwrap();
            assert_eq!(service_dir(&real).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        } else {
            assert_eq!(service_dir(&real).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// Without a docker group the socket is root's group's, whatever group
    /// it was made with; only root can try it.
    #[cfg(target_os = "linux")]
    #[test]
    fn default_access_never_keeps_the_group_the_socket_was_made_with() {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid cannot fail.
        if unsafe { libc::geteuid() } != 0 {
            return;
        }
        let dir = std::env::temp_dir().join(format!("asagiri-socket-access-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("docker.sock");
        let _listener = UnixListener::bind(&socket).unwrap();
        std::os::unix::fs::chown(&socket, Some(0), Some(4242)).unwrap();
        default_socket_access(&socket).unwrap();
        let meta = std::fs::metadata(&socket).unwrap();
        let docker = group_id(std::ffi::OsStr::new("docker")).unwrap();
        assert_eq!((meta.uid(), meta.gid(), meta.mode() & 0o777), (0, docker.unwrap_or(0), 0o660));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The bounded start-up wait passes a quick answer through, preserves its
    /// error, distinguishes a worker panic from a timeout, and gives up on a
    /// call stuck in the kernel (#1369). Also verifies `probe_store_index` is
    /// strictly non-mutating even when `images.json` is missing or corrupt.
    #[test]
    fn wait_bounded_gives_up_on_a_stuck_call() {
        assert_eq!(wait_bounded(Duration::from_secs(5), || Ok(7)).unwrap(), 7);
        let failed: io::Result<()> = wait_bounded(Duration::from_secs(5), || Err(io::Error::other("nope")));
        assert_eq!(failed.unwrap_err().to_string(), "nope");
        let stuck = wait_bounded(Duration::from_millis(10), || {
            std::thread::sleep(Duration::from_millis(100));
            Ok(())
        });
        assert_eq!(stuck.unwrap_err().kind(), io::ErrorKind::TimedOut);
        let panicked: io::Result<()> = wait_bounded(Duration::from_secs(5), || panic!("boom"));
        assert_eq!(panicked.unwrap_err().kind(), io::ErrorKind::Other);

        let dir = std::env::temp_dir().join(format!("asagiri-probe-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(probe_store_index(&dir).is_ok(), "missing images.json is fine");
        let idx = dir.join("images.json");
        std::fs::write(&idx, b"{not valid json").unwrap();
        assert!(probe_store_index(&dir).is_ok(), "corrupt images.json must not fail or be rewritten by probe");
        assert_eq!(std::fs::read(&idx).unwrap(), b"{not valid json");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn root_linux_default_socket_and_overrides() {
        use std::ffi::OsStr;
        let service = || Some(PathBuf::from("/run/asagiri/docker.sock"));
        assert_eq!(socket_path_for(None, service, Some(OsStr::new("/root"))).unwrap(), PathBuf::from("/run/asagiri/docker.sock"));
        assert_eq!(socket_path_for(None, service, None).unwrap(), PathBuf::from("/run/asagiri/docker.sock"));
        assert_eq!(
            socket_path_for(Some(OsStr::new("/custom/asagiri.sock")), service, Some(OsStr::new("/root"))).unwrap(),
            PathBuf::from("/custom/asagiri.sock")
        );
        // Not root's Linux service (another user, or root in WSL): the home socket.
        assert_eq!(
            socket_path_for(None, || None, Some(OsStr::new("/home/alice"))).unwrap(),
            PathBuf::from("/home/alice").join(crate::flavor::STATE.get()).join("run/docker.sock")
        );
        assert!(socket_path_for(None, || None, None).is_err());
        assert!(allows_home_socket_alias(None));
        assert!(allows_home_socket_alias(Some(OsStr::new("/run/asagiri/docker.sock"))));
        assert!(!allows_home_socket_alias(Some(OsStr::new("/custom/asagiri.sock"))));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn default_socket_access_uses_0660_never_world_writable_and_selects_docker_group() {
        use std::ffi::OsStr;
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("asagiri-daemon-sock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("docker.sock");
        let _listener = UnixListener::bind(&sock).unwrap();
        std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600)).unwrap();

        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o7777;

        // With a `docker` group: that group and 0660 (never 0666).
        // SAFETY: getegid cannot fail.
        let my_gid = unsafe { libc::getegid() };
        let mut applied = Vec::new();
        default_socket_access_with(
            &sock,
            |g| {
                assert_eq!(g, OsStr::new("docker"));
                Ok(Some(my_gid))
            },
            |p, gid| {
                applied.push(gid);
                std::os::unix::fs::chown(p, None, Some(gid))
            },
        )
        .unwrap();
        assert_eq!(applied, vec![my_gid]);
        assert_eq!(mode(&sock), 0o660);
        assert_eq!(mode(&sock) & 0o007, 0, "socket must forbid world access (never 0666)");
        assert_eq!(std::fs::metadata(&sock).unwrap().gid(), my_gid);

        // Without `docker` but with `asagiri`: the asagiri group, and 0660 (never 0666).
        std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600)).unwrap();
        let mut looked_up = Vec::new();
        let mut applied = Vec::new();
        default_socket_access_with(
            &sock,
            |g| {
                looked_up.push(g.to_os_string());
                Ok((g == OsStr::new("asagiri")).then_some(my_gid))
            },
            |p, gid| {
                applied.push(gid);
                std::os::unix::fs::chown(p, None, Some(gid))
            },
        )
        .unwrap();
        assert_eq!(looked_up, vec![OsStr::new("docker"), OsStr::new("asagiri")]);
        assert_eq!(applied, vec![my_gid]);
        assert_eq!(mode(&sock), 0o660);
        assert_eq!(mode(&sock) & 0o007, 0, "socket must forbid world access (never 0666)");

        // Without a `docker` or `asagiri` group: root's group (0), and 0660.
        std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600)).unwrap();
        let mut applied = Vec::new();
        default_socket_access_with(&sock, |_| Ok(None), |_, gid| {
            applied.push(gid);
            Ok(())
        })
        .unwrap();
        assert_eq!(applied, vec![0]);
        assert_eq!(mode(&sock), 0o660);
        assert_eq!(mode(&sock) & 0o007, 0, "socket must forbid world access (never 0666)");

        // An unmapped gid in a user namespace (EINVAL) falls back to root's group at 0660.
        std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600)).unwrap();
        let mut attempts = Vec::new();
        default_socket_access_with(
            &sock,
            |_| Ok(Some(999)),
            |_, gid| {
                attempts.push(gid);
                if gid != 0 {
                    return Err(io::Error::from_raw_os_error(libc::EINVAL));
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(attempts, vec![999, 0]);
        assert_eq!(mode(&sock), 0o660);

        // Any other chown failure stops the daemon, and the socket stays the owner's.
        std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600)).unwrap();
        let err = default_socket_access_with(&sock, |_| Ok(Some(999)), |_, _| Err(io::Error::from_raw_os_error(libc::EPERM))).unwrap_err();
        assert_eq!(err.raw_os_error(), Some(libc::EPERM));
        assert_eq!(mode(&sock), 0o600);

        // A lookup that fails (a directory service that is down) is not a
        // missing group: the daemon does not start, and the socket stays 0600.
        let err = default_socket_access_with(&sock, |_| Err(io::Error::other("group lookup failed")), |_, _| unreachable!()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Other);
        assert_eq!(mode(&sock), 0o600);

        // Explicit ASAGIRI_SOCKET_GROUP fails closed when the group does not exist.
        assert_eq!(socket_group(&sock, OsStr::new("asagiri-no-such-group-127")).unwrap_err().kind(), io::ErrorKind::NotFound);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn peer_authorization_allows_container_uid_when_unmanaged_and_denies_without_gid_or_when_managed() {
        use std::ffi::OsStr;
        // Container-only numeric UID 54321 must not exist in the host's /etc/passwd.
        const PROBE_ID: u32 = 54321;
        let has_host_entry = std::fs::read_to_string("/etc/passwd")
            .unwrap_or_default()
            .lines()
            .any(|l| l.split(':').nth(2) == Some("54321"));
        assert!(!has_host_entry, "54321 must not be a host account");

        let dir = std::env::temp_dir().join(format!("asagiri-peer-auth-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let sock = dir.join("docker.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        // SAFETY: getegid cannot fail.
        let sock_gid = unsafe { libc::getegid() };
        default_socket_access_with(&sock, |_| Ok(Some(sock_gid)), |p, gid| std::os::unix::fs::chown(p, None, Some(gid))).unwrap();

        let m = std::fs::metadata(&sock).unwrap();
        let mode = m.permissions().mode() & 0o7777;
        assert_eq!(mode, 0o660);
        // Group rw (0o060) lets a container UID with supplementary `sock_gid` connect;
        // other is 0 (0o007 == 0) so the kernel denies any UID/GID lacking `sock_gid` with EACCES.
        assert_eq!(mode & 0o070, 0o060);
        assert_eq!(mode & 0o007, 0);

        let (_client, server) = UnixStream::pair().unwrap();
        // 1. When ASAGIRI_SOCKET_GROUP is unset (`gate` is `None`), a connected peer that
        // passed the kernel's 0660 group check is admitted without requiring an `/etc/passwd` entry.
        assert!(admit_connection(&None, &server).is_ok());

        // 2. When ASAGIRI_SOCKET_GROUP IS explicitly set, managed account-membership check is
        // enforced: container-only numeric `uid=54321` is not a member of that managed group
        // and is DENIED.
        let gate = access::Gate::new(&[sock.as_path()], OsStr::new("root")).unwrap();
        assert!(!gate.allowed_for_test(PROBE_ID).unwrap(), "non-NSS peer must be denied by managed ASAGIRI_SOCKET_GROUP gate");

        // SAFETY: geteuid cannot fail.
        if unsafe { libc::geteuid() } == 0 {
            let try_connect = |with_sock_gid: bool| -> io::ErrorKind {
                // SAFETY: fork in a test; the child only drops privileges, connects and exits with raw errno.
                unsafe {
                    let pid = libc::fork();
                    if pid == 0 {
                        let rc = if with_sock_gid {
                            let gids = [sock_gid as libc::gid_t];
                            libc::setgroups(1, gids.as_ptr())
                        } else {
                            libc::setgroups(0, std::ptr::null())
                        };
                        if rc != 0 || libc::setgid(PROBE_ID) != 0 || libc::setuid(PROBE_ID) != 0 {
                            libc::_exit(126);
                        }
                        match UnixStream::connect(&sock) {
                            Ok(_) => libc::_exit(0),
                            Err(e) => libc::_exit(e.raw_os_error().unwrap_or(1).clamp(1, 125)),
                        }
                    }
                    let mut status = 0;
                    libc::waitpid(pid, &mut status, 0);
                    let code = libc::WEXITSTATUS(status);
                    if code == 0 {
                        io::ErrorKind::Other
                    } else {
                        io::Error::from_raw_os_error(code).kind()
                    }
                }
            };
            // Denied by kernel 0660 when lacking `sock_gid`.
            assert_eq!(try_connect(false), io::ErrorKind::PermissionDenied);
            // Allowed by kernel 0660 when carrying supplementary `sock_gid`, and admitted when ASAGIRI_SOCKET_GROUP is unset.
            assert_eq!(try_connect(true), io::ErrorKind::Other);
            let (accepted, _) = listener.accept().unwrap();
            assert!(admit_connection(&None, &accepted).is_ok());
            // Denied by managed `ASAGIRI_SOCKET_GROUP` gate even after kernel 0660 connect.
            assert!(admit_connection(&Some(gate), &accepted).is_err());
        }
        let _ = listener;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn linux_root_check_sudo_uid_and_docker_sock_symlink() {
        // Non-root fails immediately with actionable error; root / rootless userns (euid 0) succeeds.
        assert!(ensure_linux_root(0).is_ok());
        let err = ensure_linux_root(1000).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(
            err.to_string(),
            "on Linux, Asagiri runs containers on this machine's kernel and needs root: run `sudo asagiri host-access $USER` (or `sudo asagiri daemon`)"
        );

        // SUDO_UID parsing accepts valid non-zero uids only.
        assert_eq!(sudo_uid_from(None), None);
        assert_eq!(sudo_uid_from(Some(OsStr::new(""))), None);
        assert_eq!(sudo_uid_from(Some(OsStr::new("0"))), None);
        assert_eq!(sudo_uid_from(Some(OsStr::new("4294967295"))), None);
        assert_eq!(sudo_uid_from(Some(OsStr::new("abc"))), None);
        assert_eq!(sudo_uid_from(Some(OsStr::new("-1"))), None);
        assert_eq!(sudo_uid_from(Some(OsStr::new("1000"))), Some(1000));

        // /run/docker.sock symlink creation and clean shutdown removal.
        let dir = std::env::temp_dir().join(format!("asagiri-docker-sock-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("run/asagiri")).unwrap();
        std::fs::create_dir_all(dir.join("var/run")).unwrap();
        std::fs::create_dir_all(dir.join("etc/asagiri")).unwrap();
        let target = dir.join("run/asagiri/docker.sock");
        let run_link = dir.join("run/docker.sock");
        let var_run_link = dir.join("var/run/docker.sock");
        let no_sock = dir.join("etc/asagiri/no-docker-sock");
        std::fs::write(&target, "").unwrap();

        // Creates symlink when neither path is occupied, and removes it when pointing to target.
        maybe_link_docker_sock(&run_link, &var_run_link, &target, &no_sock);
        assert_eq!(std::fs::read_link(&run_link).unwrap(), target);
        cleanup_docker_sock_symlink(&run_link, &target);
        assert!(!path_occupied(&run_link));

        // Respects `/etc/asagiri/no-docker-sock` when WSL socket integration was disabled (#1131).
        std::fs::write(&no_sock, "").unwrap();
        maybe_link_docker_sock(&run_link, &var_run_link, &target, &no_sock);
        assert!(!path_occupied(&run_link), "no-docker-sock marker must suppress /run/docker.sock creation");
        std::fs::remove_file(&no_sock).unwrap();

        // Does not overwrite an existing /var/run/docker.sock (file, socket, or dangling symlink).
        std::os::unix::fs::symlink("/mnt/wsl/asagiri/sockets/Ubuntu/docker.sock", &var_run_link).unwrap();
        maybe_link_docker_sock(&run_link, &var_run_link, &target, &no_sock);
        assert!(!path_occupied(&run_link));
        std::fs::remove_file(&var_run_link).unwrap();

        // Does not overwrite or delete a /run/docker.sock owned by another engine.
        let other = dir.join("other.sock");
        std::os::unix::fs::symlink(&other, &run_link).unwrap();
        maybe_link_docker_sock(&run_link, &var_run_link, &target, &no_sock);
        assert_eq!(std::fs::read_link(&run_link).unwrap(), other);
        cleanup_docker_sock_symlink(&run_link, &target);
        assert_eq!(std::fs::read_link(&run_link).unwrap(), other);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn connection_cap_enforces_limit_and_releases_on_drop() {
        let cap = std::sync::Arc::new(ConnCap::new("test", 2));
        let p1 = cap.try_acquire().expect("first slot");
        let p2 = cap.try_acquire().expect("second slot");
        assert_eq!(cap.open(), 2);
        assert!(cap.try_acquire().is_none(), "third slot must be rejected at cap");
        assert_eq!(cap.open(), 2, "rejected acquire must never exceed limit");

        drop(p1);
        assert_eq!(cap.open(), 1);
        let p3 = cap.try_acquire().expect("slot freed after drop");
        assert_eq!(cap.open(), 2);
        assert!(cap.try_acquire().is_none());

        drop(p2);
        drop(p3);
        assert_eq!(cap.open(), 0);
    }

    #[test]
    fn host_and_container_connection_caps_are_isolated() {
        // Host and WSL callers share the host pool; containers use a separate pool.
        assert!(std::sync::Arc::ptr_eq(open_conns_for(&caller::Caller::Host), host_open_conns()));
        assert!(std::sync::Arc::ptr_eq(open_conns_for(&caller::Caller::Wsl("Ubuntu".into())), host_open_conns()));
        assert!(std::sync::Arc::ptr_eq(open_conns_for(&caller::Caller::Container), container_open_conns()));
        assert!(!std::sync::Arc::ptr_eq(host_open_conns(), container_open_conns()));
        // Each pool admits the configured limit (`ASAGIRI_MAX_CONNECTIONS`, 2048 by default).
        assert_eq!(host_open_conns().limit, configured_open_conns());
        assert_eq!(container_open_conns().limit, configured_open_conns());

        // Exhausting every container slot must never starve host or WSL connections.
        let mut container_permits = Vec::with_capacity(configured_open_conns());
        while let Some(p) = try_acquire_container_conn() {
            container_permits.push(p);
        }
        assert_eq!(container_open_conns().open(), configured_open_conns());
        assert!(try_acquire_container_conn().is_none(), "container pool must reject once full");

        let host_permit = try_acquire_host_conn().expect("host pool must stay available when container pool is full");
        drop(host_permit);
        drop(container_permits);
        assert_eq!(container_open_conns().open(), 0);
    }

    #[test]
    fn serve_listener_enforces_connection_cap_and_reclaims_slots() {
        let dir = std::env::temp_dir().join(format!("asagiri-conn-cap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("docker.sock");
        let listener = UnixListener::bind(&sock).unwrap();

        let cap = std::sync::Arc::new(ConnCap::new("test", 2));
        let (entered_tx, entered_rx) = std::sync::mpsc::channel::<()>();
        let cap_srv = cap.clone();
        // Kept open for the whole test: the accept loop runs until it closes.
        let (_cancel, cancelled) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            serve_listener(
                listener,
                move |mut conn| {
                    let _ = entered_tx.send(());
                    // Wait until the client writes a byte or closes, then reply "ok".
                    let mut b = [0u8; 1];
                    if conn.read(&mut b).is_ok_and(|n| n > 0) {
                        let _ = conn.write_all(b"ok");
                    }
                    Ok(())
                },
                #[cfg(target_os = "linux")]
                None,
                #[cfg(target_os = "linux")]
                None,
                cancelled,
                cap_srv,
            );
        });

        let mut c1 = UnixStream::connect(&sock).unwrap();
        let mut c2 = UnixStream::connect(&sock).unwrap();
        entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(cap.open(), 2);

        // Third concurrent connection is dropped immediately without entering handler.
        let mut c3 = UnixStream::connect(&sock).unwrap();
        c3.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut buf = [0u8; 8];
        match c3.read(&mut buf) {
            Ok(0) => {}
            Err(e) if matches!(e.kind(), io::ErrorKind::ConnectionReset | io::ErrorKind::BrokenPipe) => {}
            other => panic!("expected immediate close at cap, got {other:?}"),
        }
        assert!(entered_rx.try_recv().is_err(), "capped connection must not invoke handler");
        assert_eq!(cap.open(), 2);

        // Finishing c1 releases its slot so a new connection c4 is served.
        c1.write_all(b"x").unwrap();
        let mut reply = [0u8; 2];
        c1.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"ok");
        drop(c1);

        let deadline = Instant::now() + Duration::from_secs(2);
        while cap.open() >= 2 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(cap.open(), 1, "closing first connection must release its slot");

        let mut c4 = UnixStream::connect(&sock).unwrap();
        entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        c4.write_all(b"y").unwrap();
        c4.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"ok");
        drop(c4);

        c2.write_all(b"z").unwrap();
        c2.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"ok");
        drop(c2);

        let deadline = Instant::now() + Duration::from_secs(2);
        while cap.open() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(cap.open(), 0, "all connection slots must be released");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exclusive_daemon_lock_prevents_second_daemon_from_stealing_socket() {
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("asagiri-daemon-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let sock = dir.join("run/docker.sock");
        let lock_file = daemon_lock_path(&sock);
        assert_eq!(lock_file, dir.join("run/daemon.lock"));
        assert!(!is_daemon_locked(&sock));

        let first = acquire_daemon_lock(&sock, Duration::from_millis(50))
            .unwrap()
            .expect("first daemon acquires daemon.lock");
        let mode = std::fs::metadata(&lock_file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "daemon.lock must be 0600, got {mode:o}");
        assert!(is_daemon_locked(&sock));

        // Not bind_api_socket: its umask(0o177) is process-wide, and folders
        // other tests make meanwhile would come out with no search bit.
        let listener = UnixListener::bind(&sock).unwrap();
        let sock_ino_before = std::fs::metadata(&sock).unwrap().ino();

        // A second daemon attempt while the first holds `daemon.lock` returns `Ok(None)`
        // without unlinking or replacing `docker.sock`.
        let second = acquire_daemon_lock(&sock, Duration::from_millis(60)).unwrap();
        assert!(second.is_none(), "second daemon must not acquire held daemon.lock");
        assert!(sock.exists(), "existing docker.sock must remain on disk");
        assert_eq!(std::fs::metadata(&sock).unwrap().ino(), sock_ino_before, "docker.sock inode must not be replaced");
        assert!(UnixStream::connect(&sock).is_ok(), "first daemon listener must still accept connections");

        // If the retiring daemon drops `daemon.lock` within the wait window, the next daemon acquires it cleanly.
        let sock_wait = sock.clone();
        let waiter = std::thread::spawn(move || acquire_daemon_lock(&sock_wait, Duration::from_secs(2)).unwrap().is_some());
        std::thread::sleep(Duration::from_millis(40));
        drop(listener);
        drop(first);
        assert!(waiter.join().unwrap(), "next daemon must acquire daemon.lock once retiring daemon releases it");
        assert!(!is_daemon_locked(&sock));

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod connection_limit_tests {
    use super::connection_limit;

    // Every value is proved for connection_limit_value
    // (proofs/asagiri-daemon-connection-limit.rs); this checks the wrapper:
    // the bytes it passes and the error it makes of a refusal.
    #[test]
    fn bounds_and_default_are_explicit() {
        assert_eq!(connection_limit(None).unwrap(), 2048);
        for value in ["1", "4096"] {
            assert_eq!(connection_limit(Some(value)).unwrap(), value.parse::<usize>().unwrap());
        }
        for value in ["", "0", "4097", "+1"] {
            assert_eq!(connection_limit(Some(value)).unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
        }
    }
}

#[cfg(test)]
mod live_checkpoint_tests {
    #[test]
    fn live_checkpoints_are_off_unless_switched_on() {
        assert!(!super::live_checkpoint_setting(None));
        for value in ["", "0", "false", "no", "off", "2", "true", "yes", "on", " 1", "1 "] {
            assert!(!super::live_checkpoint_setting(Some(std::ffi::OsStr::new(value))), "{value:?}");
        }
        assert!(super::live_checkpoint_setting(Some(std::ffi::OsStr::new("1"))));
    }
}

#[cfg(test)]
mod containerd_api_tests {
    use super::containerd_api_setting;

    #[test]
    fn containerd_api_is_off_unless_switched_on() {
        assert!(!containerd_api_setting(None));
        for value in ["", "0", "false", "no", "off", "2", "true", "yes", "on", " 1", "1 "] {
            assert!(!containerd_api_setting(Some(std::ffi::OsStr::new(value))), "{value:?}");
        }
        assert!(containerd_api_setting(Some(std::ffi::OsStr::new("1"))));
    }

    #[test]
    fn only_a_mac_or_wsl_reads_the_trusted_roots_at_start() {
        #[cfg(target_os = "macos")]
        assert!(super::warm_roots_at_start());
        #[cfg(target_os = "linux")]
        assert_eq!(super::warm_roots_at_start(), super::hostroots::in_wsl(), "a Linux host reads its roots on first use");
    }
}
