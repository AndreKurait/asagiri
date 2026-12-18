//! `asagiri daemon`: owns the VM and serves the Docker Engine API on a Unix
//! socket. The docker CLI (context `asagiri`), the asagiri CLI and the window are
//! all clients of it.

#[cfg(target_os = "linux")]
pub mod access;
mod accept;
mod address_gap;
mod api;
mod balloon;
mod binds;
mod caller;
#[cfg(target_os = "linux")]
mod wsl_sockets;
mod builder;
mod buildkit;
pub mod dns;
pub mod tls;
pub mod proxy;
mod detach;
mod domains;
mod engine;
mod filters;
mod health;
mod health_transition;
mod hostetc;
mod hostopts;
mod mirror;
mod http;
mod http_number;
mod storage;
mod treecopy;
mod identity;
mod layer_admission;
mod lifecycle_advance;
mod lifecycle_generation;
mod layer_transfers;
mod logfile;
mod names;
mod network;
#[cfg(target_os = "macos")]
pub(crate) mod nfs;
mod ops;
mod top;
mod pool;
pub(crate) mod ports;
mod pulls;
mod registry_mirrors;
mod registry_config;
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

/// `~/.asagiri` (`~/.asagiri-dev` for Asagiri Dev): the daemon's state (the CA key, proxy settings). Always under
/// HOME: `ASAGIRI_SOCKET` may point the socket anywhere, but it must not move
/// private state into a directory another user can prepare.
pub fn state_dir() -> io::Result<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| io::Error::other("HOME is not set"))?;
    Ok(home.join(crate::flavor::STATE.get()))
}

/// Root on Linux uses `/run/asagiri/docker.sock`; other users use their home.
/// So does root in WSL: asagiri-win's bridge, and the boot command of an Asagiri
/// already installed there, know the engine by its home socket.
pub fn socket_path() -> io::Result<PathBuf> {
    if let Some(s) = std::env::var_os("ASAGIRI_SOCKET") {
        return Ok(PathBuf::from(s));
    }
    #[cfg(target_os = "linux")]
    // SAFETY: geteuid cannot fail.
    if unsafe { libc::geteuid() } == 0 && binds::wsl().is_none() {
        return Ok(crate::client::service_socket());
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| io::Error::other("HOME is not set"))?;
    Ok(home.join(crate::flavor::STATE.get()).join("run/docker.sock"))
}

/// Raises the soft open-file limit to the hard one, as Go does for dockerd.
/// launchd starts the daemon with 256, and each relayed connection holds
/// four or five descriptors: a LAN client opening ~60 connections to a
/// published port ran it out, and the daemon fell over with its VM.
fn raise_open_files() {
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

fn connection_limit(value: Option<&str>) -> io::Result<usize> {
    let Some(value) = value else { return Ok(2048) };
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(limit @ 1..=4096) = value.parse::<usize>() {
            return Ok(limit);
        }
    }
    Err(io::Error::new(io::ErrorKind::InvalidInput, "ASAGIRI_MAX_CONNECTIONS must be an integer from 1 to 4096"))
}

pub fn run(_args: &[String]) -> io::Result<()> {
    let configured_limit = std::env::var("ASAGIRI_MAX_CONNECTIONS").map_err(|e| match e {
        std::env::VarError::NotPresent => io::Error::new(io::ErrorKind::NotFound, e),
        _ => io::Error::new(io::ErrorKind::InvalidInput, e),
    });
    let max_open_conns = match configured_limit {
        Ok(value) => connection_limit(Some(&value))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => connection_limit(None)?,
        Err(e) => return Err(e),
    };
    let t0 = Instant::now();
    raise_open_files();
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
    let _ = std::fs::remove_file(&socket); // stale, from a daemon that died
    let access_group = std::env::var_os("ASAGIRI_SOCKET_GROUP");
    let listener = bind_api_socket(&socket, access_group.as_deref(), #[cfg(target_os = "linux")] service)?;
    #[cfg(target_os = "linux")]
    let gate = socket_gate(&socket, access_group.as_deref())?;
    let root = match asagiri_image::Store::default_root() {
        Ok(root) => root,
        Err(error) => {
            let Some(missing) = asagiri_image::storage::unavailable(&error).map(PathBuf::from) else { return Err(error) };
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
            serve_listener(listener, move |conn| storage::serve_unavailable(conn, &missing), #[cfg(target_os = "linux")] gate, cancelled, max_open_conns);
            return Ok(());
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
        if let Some(group) = std::env::var_os("ASAGIRI_CONTAINER_SOCKET_GROUP") {
            // Container identities need not have accounts on the host. This
            // explicit grant uses Unix credentials and leaves the host API's
            // account-based access policy unchanged.
            (bind_api_socket(&path, Some(&group), service)?, None)
        } else {
            let listener = bind_api_socket(&path, access_group.as_deref(), service)?;
            (listener, socket_gate(&path, access_group.as_deref())?)
        }
    };
    registry_config::initialize()?;
    asagiri_image::set_registry_settings_source(registry_config::image_settings);
    asagiri_image::store::set_error_log(|message| diag::error!("image store", detail = message));
    let store = asagiri_image::Store::open(root)?;
    let engine = engine::Engine::boot(store).inspect_err(|e| diag::error!("engine did not start", error = e))?;
    diag::info!("engine ready", version = env!("CARGO_PKG_VERSION"), ms = t0.elapsed().as_millis(), socket = format!("unix://{}", socket.display()));
    storage::after_restart(&engine);
    // Crash files from earlier runs, if the person said they may go.
    diag::report::spawn_crash_sender(Duration::from_secs(30), Some(Duration::from_secs(6 * 3600)));
    // Container files in Finder, at ~/Asagiri. A Linux host has them on its
    // own disk already.
    #[cfg(target_os = "macos")]
    finder(&engine);
    asagiri_image::set_proxy_source(proxy::for_registry);
    // The managed BuildKit stops itself when builds have been idle a while.
    builder::watch(engine.clone());
    // A Kubernetes node the engine restarted gets its kubectl context.
    crate::k8s::sync_at_start();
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

    watch_own_app(engine.clone(), socket.clone());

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
        let _ = std::fs::remove_file(&sock);
        #[cfg(target_os = "linux")]
        wsl_sockets::cleanup();
        on_signal.shutdown();
        // Give the guest a moment to power off before the VM is released.
        std::thread::sleep(std::time::Duration::from_millis(50));
        std::process::exit(0);
    })?;

    #[cfg(target_os = "linux")]
    {
        let engine = engine.clone();
        std::thread::Builder::new().name("asagiri-container-api".into()).spawn(move || {
            serve_listener(container_endpoint.0, move |conn| api::serve_as(conn, engine.clone(), caller::Caller::Container), container_endpoint.1, container_cancelled, max_open_conns);
        })?;
    }
    serve_listener(listener, move |conn| api::serve_as(conn, engine.clone(), caller::Caller::Host), #[cfg(target_os = "linux")] gate, cancelled, max_open_conns);
    // Cancellation must not let the main thread exit before guest shutdown.
    let _ = signals.join();
    Ok(())
}

#[cfg(target_os = "linux")]
fn socket_gate(socket: &std::path::Path, access_group: Option<&std::ffi::OsStr>) -> io::Result<Option<std::sync::Arc<access::Gate>>> {
    Ok(match access_group {
        Some(group) => {
            let gate = access::Gate::new(socket, group)?;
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

fn serve_listener(listener: UnixListener, serve: impl Fn(UnixStream) -> io::Result<()> + Send + Sync + 'static, #[cfg(target_os = "linux")] gate: Option<std::sync::Arc<access::Gate>>, cancelled: std::sync::mpsc::Receiver<()>, max_open_conns: usize) {
    let serve = std::sync::Arc::new(serve);
    let mut accepting = accept::Retry::new(cancelled);
    while let Some((conn, _)) = accepting.next(|| listener.accept()) {
        let serve = serve.clone();
        serve_connection(conn, move |conn| serve(conn), #[cfg(target_os = "linux")] &gate, max_open_conns);
    }
}

fn serve_connection(conn: UnixStream, serve: impl FnOnce(UnixStream) -> io::Result<()> + Send + 'static, #[cfg(target_os = "linux")] gate: &Option<std::sync::Arc<access::Gate>>, max_open_conns: usize) {
    // One thread per connection, and a connection costs nothing to open:
    // cap the open ones, so a local flood cannot pile up threads without
    // bound. Reads are bounded in `api::serve` too.
    static OPEN_CONNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    struct ReleaseOpenConn;
    impl Drop for ReleaseOpenConn {
        fn drop(&mut self) {
            OPEN_CONNS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
    if OPEN_CONNS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= max_open_conns {
        OPEN_CONNS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        diag::warn!("too many open connections; the new one was not served", limit = max_open_conns);
        return;
    }
    // Own the slot before spawning: a failed spawn drops its closure too.
    let open = ReleaseOpenConn;
    #[cfg(target_os = "linux")]
    let gate = gate.clone();
    let spawned = std::thread::Builder::new().name("asagiri-api".into()).spawn(move || {
        let _open = open;
        // Checked here, not in the accept loop: a slow user lookup holds up
        // this connection only.
        #[cfg(target_os = "linux")]
        let _seat = match &gate {
            Some(gate) => match gate.admit(&conn) {
                Some(seat) => Some(seat),
                None => return,
            },
            None => None,
        };
        let _ = serve(conn);
    });
    if let Err(e) = spawned {
        diag::error!("cannot start a connection thread", error = e);
    }
}

/// When the app this daemon runs from is deleted (appwatch.rs): docker
/// build handed back (buildwith.rs: what was there before; the choice
/// stays, so the app taken up again takes it again), and the engine stops.
fn watch_own_app(engine: std::sync::Arc<engine::Engine>, socket: std::path::PathBuf) {
    crate::appwatch::watch(move |exe| {
        diag::error!("the app this engine runs from was deleted; stopping and handing docker build back", path = exe.display());
        if let Err(e) = crate::buildwith::places().and_then(|p| p.give_back()) {
            diag::warn!("docker build not handed back", error = e);
        }
        #[cfg(target_os = "macos")]
        nfs::unmount();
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
/// 0660 root:docker, or root:root where there is no docker group. A lookup
/// that fails is not a missing group: the daemon doesn't start.
#[cfg(target_os = "linux")]
fn default_socket_access(socket: &std::path::Path) -> io::Result<()> {
    let gid = group_id(std::ffi::OsStr::new("docker"))?;
    // Root's group by number, and before the mode: the socket was made with
    // the group the daemon ran with, which need not be root's.
    std::os::unix::fs::lchown(socket, Some(0), Some(gid.unwrap_or(0)))?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o660))?;
    match gid {
        Some(gid) => diag::info!("socket access", group = "docker", gid = gid),
        // Minimal Linux installations may have no docker group.
        None => diag::warn!("no docker group: socket access is for root's group", gid = 0),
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
}

#[cfg(test)]
mod connection_limit_tests {
    use super::connection_limit;

    #[test]
    fn bounds_and_default_are_explicit() {
        assert_eq!(connection_limit(None).unwrap(), 2048);
        for value in ["1", "256", "1024", "2048", "4096"] {
            assert_eq!(connection_limit(Some(value)).unwrap(), value.parse::<usize>().unwrap());
        }
        for value in ["", "0", "4097", "-1", "+1", " 256", "256 ", "unlimited", "184467440737095516160"] {
            assert_eq!(connection_limit(Some(value)).unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
        }
    }
}
