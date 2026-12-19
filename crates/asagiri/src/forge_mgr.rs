//! Standalone `asagiri-forge` executable discovery, persistent worker lifecycle
//! (Unix-socket + `SCM_RIGHTS`), hot-swap upgrades, and independent verified
//! release updates.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use ring::rand::SecureRandom as _;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::forge_rpc::{self, PROTOCOL_VERSION, b64};

/// Largest `asagiri-forge` release archive accepted (256 MiB).
const MAX_FORGE_DOWNLOAD: u64 = 256 << 20;

/// Metadata returned by `<asagiri-forge> version --json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgeBinary {
    pub path: PathBuf,
    pub version: String,
    pub protocol: u32,
}

/// Release feed document at `latest-forge-<os>-<arch>.json`.
#[derive(serde::Deserialize, serde::Serialize, Clone, Debug)]
pub struct ForgeRelease {
    pub version: String,
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub signature: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub notes_url: String,
    #[serde(default)]
    pub size: u64,
}

/// Summary returned by `GET /asagiri/builder/check` and CLI `asagiri builder check`.
#[derive(Debug, Clone)]
pub struct UpdateCheck {
    pub installed: bool,
    pub current: Option<String>,
    pub latest: String,
    pub update_available: bool,
    pub notes: String,
    pub notes_url: String,
    pub size: u64,
}

#[derive(Debug, Clone)]
struct CachedUpdate {
    version: String,
    notes: String,
    notes_url: String,
    size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ProbeKey {
    path: PathBuf,
    mtime_sec: i64,
    mtime_nsec: i64,
    size: u64,
}

static PROBE_CACHE: Mutex<Option<HashMap<ProbeKey, Option<ForgeBinary>>>> = Mutex::new(None);
static CACHED_UPDATE: Mutex<Option<CachedUpdate>> = Mutex::new(None);

struct ManagedWorker {
    socket: PathBuf,
    version: String,
    child: Child,
}

static WORKER: Mutex<Option<ManagedWorker>> = Mutex::new(None);
static INSTALL_LOCK: Mutex<()> = Mutex::new(());

/// Whether automatic first-build installation of `asagiri-forge` is enabled.
/// Off unless the person turns it on with `ASAGIRI_FORGE_AUTO_INSTALL`
/// (Asagiri bundles no Forge build and has no default Forge feed);
/// `ASAGIRI_FORGE_NO_AUTO_INSTALL` still wins.
pub fn auto_install_enabled() -> bool {
    env_truthy("ASAGIRI_FORGE_AUTO_INSTALL") && !env_truthy("ASAGIRI_FORGE_NO_AUTO_INSTALL")
}

/// Ensures `asagiri-forge` is installed (unless `ASAGIRI_FORGE_BIN` overrides it),
/// serializing concurrent auto-install attempts.
pub fn ensure_installed() -> io::Result<ForgeBinary> {
    if let Some(bin) = best_binary() {
        return Ok(bin);
    }
    if let Some(explicit) = env_nonempty("ASAGIRI_FORGE_BIN") {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("ASAGIRI_FORGE_BIN ({explicit}) is missing or invalid"),
        ));
    }
    let _g = INSTALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(bin) = best_binary() {
        return Ok(bin);
    }
    install_latest()
}

#[derive(Debug)]
pub enum ConnectError {
    NotInstalled,
    Io(io::Error),
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConnectError::NotInstalled => write!(f, "asagiri-forge is not installed"),
            ConnectError::Io(e) => e.fmt(f),
        }
    }
}

fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

fn env_truthy(name: &str) -> bool {
    matches!(env_nonempty(name).as_deref(), Some("1" | "true" | "TRUE" | "yes" | "on"))
}

fn random_hex(bytes: usize) -> io::Result<String> {
    let mut buf = vec![0u8; bytes];
    ring::rand::SystemRandom::new()
        .fill(&mut buf)
        .map_err(|_| io::Error::other("no random source"))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

/// Managed directory where `asagiri builder update` installs `bin/asagiri-forge`.
pub fn forge_install_dir() -> io::Result<PathBuf> {
    if let Some(override_dir) = env_nonempty("ASAGIRI_FORGE_DIR") {
        return Ok(PathBuf::from(override_dir));
    }
    #[cfg(target_os = "linux")]
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } == 0 {
        return Ok(PathBuf::from("/var/lib/asagiri/forge"));
    }
    Ok(crate::daemon::state_dir()?.join("forge"))
}

/// Whether `path` resolves to the `asagiri` multicall binary itself rather than
/// a standalone `asagiri-forge` executable.
fn is_asagiri_multicall(path: &Path) -> bool {
    let canon = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if let Ok(exe) = std::env::current_exe() {
        let exe_canon = exe.canonicalize().unwrap_or(exe);
        if canon == exe_canon {
            return true;
        }
        if let (Ok(cm), Ok(em)) = (fs::metadata(&canon), fs::metadata(&exe_canon))
            && cm.dev() == em.dev()
            && cm.ino() == em.ino()
        {
            return true;
        }
    }
    canon
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "asagiri" || n == "asagiri.exe" || n == crate::flavor::CONTEXT.1)
}

/// Verifies ownership and permissions before executing a standalone user/brew
/// `asagiri-forge` binary (important when the daemon runs as root on Linux).
fn trusted_standalone_binary(path: &Path, allow_root: bool) -> bool {
    // SAFETY: `geteuid` has no preconditions.
    let euid = unsafe { libc::geteuid() };
    let Ok(lmeta) = fs::symlink_metadata(path) else {
        return false;
    };
    if lmeta.file_type().is_symlink()
        && lmeta.uid() != euid
        && !(allow_root && lmeta.uid() == 0)
    {
        return false;
    }
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    meta.is_file()
        && (meta.mode() & 0o111) != 0
        && (meta.mode() & 0o022) == 0
        && (meta.uid() == euid || (allow_root && meta.uid() == 0))
}

fn bundled_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let push_unique = |out: &mut Vec<PathBuf>, p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    if let Ok(exe) = std::env::current_exe() {
        let real_exe = exe.canonicalize().unwrap_or_else(|_| exe.clone());
        #[cfg(target_os = "macos")]
        if let Some(contents) = real_exe.parent().and_then(Path::parent)
            && contents.join("Info.plist").is_file()
        {
            push_unique(&mut out, contents.join("Resources/bin/asagiri-forge"));
        }
        if let Some(dir) = real_exe.parent() {
            push_unique(&mut out, dir.join("asagiri-forge"));
        }
        if let Some(dir) = exe.parent() {
            push_unique(&mut out, dir.join("asagiri-forge"));
        }
    }
    if let Ok(state) = crate::daemon::state_dir() {
        push_unique(&mut out, state.join("bin/asagiri-forge"));
    }
    #[cfg(target_os = "linux")]
    for sys in [
        "/var/lib/asagiri/forge/bin/asagiri-forge",
        "/usr/libexec/asagiri/asagiri-forge",
        "/usr/lib/asagiri/asagiri-forge",
        "/run/current-system/sw/bin/asagiri-forge",
        "/usr/local/bin/asagiri-forge",
        "/usr/bin/asagiri-forge",
    ] {
        let p = PathBuf::from(sys);
        if trusted_standalone_binary(&p, true) {
            push_unique(&mut out, p);
        }
    }
    #[cfg(target_os = "macos")]
    for mac in ["/opt/homebrew/bin/asagiri-forge", "/usr/local/bin/asagiri-forge"] {
        let p = PathBuf::from(mac);
        if trusted_standalone_binary(&p, true) {
            push_unique(&mut out, p);
        }
    }
    if let Some(home) = env_nonempty("HOME") {
        let local = PathBuf::from(home).join(".local/bin/asagiri-forge");
        if trusted_standalone_binary(&local, false) {
            push_unique(&mut out, local);
        }
    }
    out
}

fn probe_binary(path: &Path) -> Option<ForgeBinary> {
    if is_asagiri_multicall(path) {
        return None;
    }
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || (meta.permissions().mode() & 0o111) == 0 {
        return None;
    }
    let key = ProbeKey {
        path: path.to_path_buf(),
        mtime_sec: meta.mtime(),
        mtime_nsec: meta.mtime_nsec(),
        size: meta.len(),
    };
    {
        let cache = PROBE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(map) = cache.as_ref()
            && let Some(cached) = map.get(&key)
        {
            return cached.clone();
        }
    }
    let probed = probe_binary_uncached(path);
    let mut cache = PROBE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.get_or_insert_with(HashMap::new).insert(key, probed.clone());
    probed
}

fn probe_binary_uncached(path: &Path) -> Option<ForgeBinary> {
    if is_asagiri_multicall(path) {
        return None;
    }
    let mut cmd = Command::new(path);
    cmd.args(["version", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::fdclean::close_extra_fds(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    if v["name"].as_str() != Some("asagiri-forge") {
        return None;
    }
    let protocol = v["protocol"].as_u64()? as u32;
    if protocol != PROTOCOL_VERSION {
        return None;
    }
    let version = v["version"].as_str()?.trim().trim_start_matches('v').to_owned();
    if version.is_empty() {
        return None;
    }
    Some(ForgeBinary {
        path: path.to_path_buf(),
        version,
        protocol,
    })
}

fn invalidate_probe_cache() {
    if let Some(map) = PROBE_CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        map.clear();
    }
}

fn pick_highest(candidates: impl IntoIterator<Item = ForgeBinary>) -> Option<ForgeBinary> {
    let mut best: Option<ForgeBinary> = None;
    for cand in candidates {
        let replace = match &best {
            None => true,
            Some(cur) => crate::update::newer(&cand.version, &cur.version),
        };
        if replace {
            best = Some(cand);
        }
    }
    best
}

/// Resolves `(active_binary, bundled_version)`.
pub fn resolve_binaries() -> (Option<ForgeBinary>, Option<String>) {
    if let Some(explicit) = env_nonempty("ASAGIRI_FORGE_BIN") {
        let b = probe_binary(Path::new(&explicit));
        let bv = b.as_ref().map(|x| x.version.clone());
        return (b, bv);
    }
    let bundled: Vec<ForgeBinary> = bundled_candidates()
        .into_iter()
        .filter_map(|p| probe_binary(&p))
        .collect();
    let bundled_version = pick_highest(bundled.iter().cloned()).map(|b| b.version);

    let mut all = Vec::new();
    if let Ok(install_dir) = forge_install_dir()
        && let Some(updated) = probe_binary(&install_dir.join("bin/asagiri-forge"))
    {
        all.push(updated);
    }
    // Put updated binary first so equal versions prefer the managed install dir,
    // while a strictly newer bundled binary still wins via `crate::update::newer`.
    all.extend(bundled);
    (pick_highest(all), bundled_version)
}

/// Highest-version valid `asagiri-forge` binary available on this host.
pub fn best_binary() -> Option<ForgeBinary> {
    resolve_binaries().0
}

#[allow(dead_code)]
pub fn best_binary_path() -> Option<PathBuf> {
    best_binary().map(|b| b.path)
}

/// Computes the worker Unix domain socket path for `state_dir`, falling back to
/// a short `0700` directory in `/private/tmp` or `/tmp` when `state_dir` would
/// overflow `sun_path`.
pub fn socket_path(state_dir: &Path) -> io::Result<PathBuf> {
    let direct = state_dir.join("build/forge.sock");
    if direct.as_os_str().len() <= 96 {
        return Ok(direct);
    }
    let canon = state_dir.canonicalize().unwrap_or_else(|_| state_dir.to_path_buf());
    let digest = Sha256::digest(canon.as_os_str().as_encoded_bytes());
    let short_hash: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    // SAFETY: geteuid has no preconditions.
    let uid = unsafe { libc::geteuid() };
    let base = if cfg!(target_os = "macos") { Path::new("/private/tmp") } else { Path::new("/tmp") };
    let dir = base.join(format!("asagiri-fk-{uid}-{short_hash}"));
    ensure_private_owner_dir(&dir)?;
    Ok(dir.join("forge.sock"))
}

fn ensure_private_owner_dir(dir: &Path) -> io::Result<()> {
    // SAFETY: geteuid has no preconditions.
    let uid = unsafe { libc::geteuid() };
    match fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let meta = fs::symlink_metadata(dir)?;
            if !meta.is_dir() || meta.uid() != uid {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("{} is not a private directory owned by uid {uid}", dir.display()),
                ));
            }
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
        }
        Err(e) => Err(e),
    }
}

fn ping_stream(sock: &UnixStream, timeout: Option<Duration>) -> io::Result<Value> {
    if let Some(t) = timeout {
        let _ = sock.set_read_timeout(Some(t));
        let _ = sock.set_write_timeout(Some(t));
    }
    forge_rpc::send_frame(sock, &json!({"op": "ping"}), &[])?;
    let (reply, _) = forge_rpc::recv_frame(sock)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "worker closed ping connection"))?;
    if timeout.is_some() {
        let _ = sock.set_read_timeout(None);
        let _ = sock.set_write_timeout(None);
    }
    if reply["ok"].as_bool() != Some(true) {
        return Err(io::Error::other("worker ping returned non-ok"));
    }
    Ok(reply)
}

/// Non-spawning check of whether the persistent `asagiri-forge` worker is alive.
pub fn worker_running(state_dir: &Path) -> bool {
    let Ok(sock_path) = socket_path(state_dir) else { return false };
    if fs::symlink_metadata(&sock_path).is_err() {
        return false;
    }
    let Ok(sock) = UnixStream::connect(&sock_path) else { return false };
    ping_stream(&sock, Some(Duration::from_millis(500))).is_ok()
}

/// Connects to the persistent `asagiri-forge worker` for `state_dir`, spawning it
/// on demand or hot-swapping an older worker if the active binary changed.
/// While Forge is off nothing is run, not even `asagiri-forge version` to
/// look at the binary: only a worker already running is used (lead s3a
/// item f).
pub fn connect_worker(state_dir: &Path) -> Result<UnixStream, ConnectError> {
    if !crate::daemon::forge_on() {
        return connect_running(state_dir).map_err(ConnectError::Io);
    }
    let bin = best_binary().ok_or(ConnectError::NotInstalled)?;
    connect_worker_with(&bin, state_dir).map_err(ConnectError::Io)
}

/// What a caller is told when Forge is off and no worker runs.
pub const FORGE_OFF_NOT_STARTED: &str = "Forge is off: no asagiri-forge worker was started";

/// The worker already running for `state_dir`, if it speaks this protocol;
/// never starts, stops or replaces one.
fn connect_running(state_dir: &Path) -> io::Result<UnixStream> {
    let sock_path = socket_path(state_dir)?;
    if let Ok(sock) = UnixStream::connect(&sock_path)
        && let Ok(pong) = ping_stream(&sock, Some(Duration::from_secs(2)))
        && pong["protocol"].as_u64() == Some(u64::from(PROTOCOL_VERSION))
    {
        return Ok(sock);
    }
    Err(io::Error::new(io::ErrorKind::PermissionDenied, FORGE_OFF_NOT_STARTED))
}

fn connect_worker_with(bin: &ForgeBinary, state_dir: &Path) -> io::Result<UnixStream> {
    let sock_path = socket_path(state_dir)?;
    let build_state = state_dir.join("build");

    // Fast path without holding the spawn lock when the current worker already matches.
    if let Ok(sock) = UnixStream::connect(&sock_path)
        && let Ok(pong) = ping_stream(&sock, Some(Duration::from_secs(2)))
        && pong["protocol"].as_u64() == Some(u64::from(PROTOCOL_VERSION))
        && pong["version"].as_str() == Some(bin.version.as_str())
    {
        return Ok(sock);
    }

    let mut guard = WORKER.lock().unwrap_or_else(|e| e.into_inner());

    // Re-check under `WORKER` lock; if an older version answers, request graceful shutdown.
    if let Ok(sock) = UnixStream::connect(&sock_path)
        && let Ok(pong) = ping_stream(&sock, Some(Duration::from_secs(2)))
    {
        if pong["protocol"].as_u64() == Some(u64::from(PROTOCOL_VERSION))
            && pong["version"].as_str() == Some(bin.version.as_str())
        {
            return Ok(sock);
        }
        crate::diag::info!(
            "hot-swapping asagiri-forge worker",
            from = pong["version"].as_str().unwrap_or("?"),
            to = bin.version
        );
        let _ = forge_rpc::send_frame(&sock, &json!({"op": "shutdown"}), &[]);
        drop(sock);
        wait_socket_gone_or_replaced(&sock_path, Duration::from_millis(500));
    }

    if let Some(mut old) = guard.take() {
        reap_child_bounded(&mut old.child, Duration::from_millis(200));
    }

    if let Some(parent) = sock_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir_all(&build_state)?;

    let mut cmd = Command::new(&bin.path);
    cmd.arg("worker")
        .arg("--socket")
        .arg(&sock_path)
        .arg("--state")
        .arg(&build_state)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::fdclean::close_extra_fds(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| io::Error::new(e.kind(), format!("spawn {}: {e}", bin.path.display())))?;

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(sock) = UnixStream::connect(&sock_path)
            && let Ok(pong) = ping_stream(&sock, Some(Duration::from_secs(2)))
            && pong["protocol"].as_u64() == Some(u64::from(PROTOCOL_VERSION))
            && pong["version"].as_str() == Some(bin.version.as_str())
        {
            *guard = Some(ManagedWorker {
                socket: sock_path,
                version: bin.version.clone(),
                child,
            });
            return Ok(sock);
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(io::Error::other(format!(
                "asagiri-forge worker ({}) exited before becoming ready: {status}",
                bin.path.display()
            )));
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("timed out waiting for asagiri-forge worker on {}", sock_path.display()),
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn wait_socket_gone_or_replaced(sock_path: &Path, limit: Duration) {
    let start = Instant::now();
    while start.elapsed() < limit {
        if UnixStream::connect(sock_path).is_err() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn reap_child_bounded(child: &mut Child, wait_limit: Duration) {
    let start = Instant::now();
    while start.elapsed() < wait_limit {
        if let Ok(Some(_)) = child.try_wait() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Gracefully shuts down any `asagiri-forge worker` started in `state_dir`.
pub fn shutdown_worker_in(state_dir: &Path) {
    if let Ok(sock_path) = socket_path(state_dir)
        && let Ok(sock) = UnixStream::connect(&sock_path)
    {
        let _ = sock.set_write_timeout(Some(Duration::from_secs(1)));
        let _ = sock.set_read_timeout(Some(Duration::from_secs(1)));
        let _ = forge_rpc::send_frame(&sock, &json!({"op": "shutdown"}), &[]);
        let _ = forge_rpc::recv_frame(&sock);
    }
    let mut guard = WORKER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(mut w) = guard.take() {
        reap_child_bounded(&mut w.child, Duration::from_secs(2));
        let _ = w.socket;
        let _ = w.version;
    }
}

/// Gracefully shuts down the daemon's managed `asagiri-forge worker` if one was started.
pub fn shutdown_worker() {
    let sock_from_slot = WORKER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|w| w.socket.clone());
    if let Some(sock_path) = sock_from_slot {
        if let Ok(sock) = UnixStream::connect(&sock_path) {
            let _ = sock.set_write_timeout(Some(Duration::from_secs(1)));
            let _ = sock.set_read_timeout(Some(Duration::from_secs(1)));
            let _ = forge_rpc::send_frame(&sock, &json!({"op": "shutdown"}), &[]);
            let _ = forge_rpc::recv_frame(&sock);
        }
        let mut guard = WORKER.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut w) = guard.take() {
            reap_child_bounded(&mut w.child, Duration::from_secs(2));
        }
    } else if let Ok(state) = crate::daemon::state_dir()
        && worker_running(&state)
    {
        shutdown_worker_in(&state);
    }
}

/// Queries step-cache records and retired layer digests from the worker.
/// Avoids spawning a worker if none is running and `<state_dir>/build/steps` does not exist.
pub fn cache_records(state_dir: &Path) -> io::Result<(Vec<Value>, Vec<String>)> {
    if !state_dir.join("build/steps").exists() && !worker_running(state_dir) {
        return Ok((Vec::new(), Vec::new()));
    }
    let sock = match connect_worker(state_dir) {
        Ok(s) => s,
        Err(ConnectError::NotInstalled) => return Ok((Vec::new(), Vec::new())),
        Err(ConnectError::Io(e)) => return Err(e),
    };
    forge_rpc::send_frame(&sock, &json!({"op": "cache_records"}), &[])?;
    let (reply, _) = forge_rpc::recv_frame(&sock)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "worker closed cache_records"))?;
    if reply["ok"].as_bool() != Some(true) {
        return Err(io::Error::other(
            reply["err"]["message"].as_str().unwrap_or("cache_records failed"),
        ));
    }
    let entries = reply["entries"].as_array().cloned().unwrap_or_default();
    let retired = reply["retired"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    Ok((entries, retired))
}

/// Prunes step-cache keys and/or forgets retired layer digests via the worker.
pub fn cache_prune(
    state_dir: &Path,
    remove_keys: &[String],
    forget_retired: &[String],
) -> io::Result<Vec<String>> {
    if remove_keys.is_empty() && forget_retired.is_empty() {
        return Ok(Vec::new());
    }
    let sock = match connect_worker(state_dir) {
        Ok(s) => s,
        Err(ConnectError::NotInstalled) => return Ok(Vec::new()),
        Err(ConnectError::Io(e)) => return Err(e),
    };
    forge_rpc::send_frame(
        &sock,
        &json!({
            "op": "cache_prune",
            "remove_keys": remove_keys,
            "forget_retired": forget_retired,
        }),
        &[],
    )?;
    let (reply, _) = forge_rpc::recv_frame(&sock)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "worker closed cache_prune"))?;
    if reply["ok"].as_bool() != Some(true) {
        return Err(io::Error::other(
            reply["err"]["message"].as_str().unwrap_or("cache_prune failed"),
        ));
    }
    Ok(reply["removed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect())
}

/// JSON `"forge"` status object embedded in `GET /asagiri/builder`.
pub fn status_json(state_dir: Option<&Path>) -> Value {
    let (active, bundled_version) = resolve_binaries();
    let running = state_dir.is_some_and(worker_running);
    let update = cached_update_for(active.as_ref().map(|b| b.version.as_str()));
    json!({
        "installed": active.is_some(),
        "version": active.as_ref().map(|b| b.version.clone()),
        "bundled_version": bundled_version,
        "path": active.as_ref().map(|b| b.path.display().to_string()),
        "worker_running": running,
        "update": update.map(|u| json!({
            "version": u.version,
            "notes": u.notes,
            "notes_url": u.notes_url,
            "size": u.size,
        })),
    })
}

fn cached_update_for(current: Option<&str>) -> Option<CachedUpdate> {
    let guard = CACHED_UPDATE.lock().unwrap_or_else(|e| e.into_inner());
    let u = guard.as_ref()?;
    let still_newer = match current {
        Some(cur) => crate::update::newer(&u.version, cur),
        None => true,
    };
    still_newer.then(|| u.clone())
}

pub fn clear_cached_update() {
    *CACHED_UPDATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

// ---- Independent Release Feed & Verified Atomic Installer ----

fn http_agent_for(url: &str) -> ureq::Agent {
    let mut cfg = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .user_agent(concat!("asagiri/", env!("CARGO_PKG_VERSION")))
        .tls_config(asagiri_image::tls_config(&asagiri_image::roots::trusted()));
    if let Some(p) = crate::daemon::proxy::ureq_for_url(url) {
        cfg = cfg.proxy(p);
    }
    asagiri_image::agent_from_config(cfg.build())
}

fn is_loopback_http(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else { return false };
    let authority = rest.split('/').next().unwrap_or(rest);
    authority == "127.0.0.1"
        || authority.starts_with("127.0.0.1:")
        || authority == "[::1]"
        || authority.starts_with("[::1]:")
}

fn configured_public_key_raw() -> Option<String> {
    env_nonempty("ASAGIRI_FORGE_PUBLIC_KEY")
        .or_else(|| option_env!("ASAGIRI_FORGE_PUBLIC_KEY").map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned))
}

fn parse_ed25519_public_key(raw: &str) -> io::Result<[u8; 32]> {
    let s = raw.trim();
    let bytes = if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        decode_hex(s)?
    } else {
        b64::decode(s).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "ASAGIRI_FORGE_PUBLIC_KEY must be 64 hex digits or 32-byte standard Base64",
            )
        })?
    };
    bytes.try_into().map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "ASAGIRI_FORGE_PUBLIC_KEY must decode to 32 Ed25519 bytes",
        )
    })
}

fn decode_signature(raw: &str) -> io::Result<[u8; 64]> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "release feed is missing its Ed25519 signature",
        ));
    }
    let bytes = if s.len() == 128 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        decode_hex(s)?
    } else {
        b64::decode(s).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "release signature is not valid hex or Base64")
        })?
    };
    bytes.try_into().map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "release Ed25519 signature must be 64 bytes",
        )
    })
}

fn decode_hex(s: &str) -> io::Result<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "odd hex length"));
    }
    (0..s.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&s[i..i + 2], 16)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid hex digit"))
        })
        .collect()
}

fn is_valid_version(v: &str) -> bool {
    let s = v.strip_prefix('v').unwrap_or(v);
    let (core, pre) = match s.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (s, None),
    };
    let numeric = |seg: &str| !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit());
    let ident = |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    !s.is_empty() && core.split('.').all(numeric) && pre.is_none_or(|p| p.split('.').all(ident))
}

fn validate_feed_or_download_url(url: &str, feed_override: Option<&str>) -> io::Result<()> {
    if url.starts_with("https://") {
        return Ok(());
    }
    let loopback_allowed = feed_override.is_some_and(is_loopback_http)
        && (configured_public_key_raw().is_some() || env_truthy("ASAGIRI_FORGE_ALLOW_LOOPBACK_HTTP"));
    if loopback_allowed && is_loopback_http(url) {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("refusing non-HTTPS update URL: {url}"),
    ))
}

/// Fetches and validates the `ForgeRelease` manifest from `ASAGIRI_FORGE_UPDATE_URL`.
/// There is no default Forge feed: without the setting nothing is fetched.
pub fn fetch_latest_release() -> io::Result<ForgeRelease> {
    let override_url = env_nonempty("ASAGIRI_FORGE_UPDATE_URL");
    let Some(feed_url) = override_url.as_deref() else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no Forge update feed configured (set ASAGIRI_FORGE_UPDATE_URL)",
        ));
    };
    validate_feed_or_download_url(feed_url, override_url.as_deref())?;
    let mut resp = http_agent_for(feed_url)
        .get(feed_url)
        .call()
        .map_err(|e| crate::update::format_ureq_call_error(feed_url, e))?;
    let body = resp
        .body_mut()
        .with_config()
        .limit(64 << 10)
        .read_to_vec()
        .map_err(|e| crate::update::format_ureq_body_error(feed_url, e))?;
    let mut rel: ForgeRelease = serde_json::from_slice(&body)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{feed_url}: {e}")))?;
    rel.version = rel.version.trim().trim_start_matches('v').to_owned();
    if !is_valid_version(&rel.version) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid asagiri-forge release version {:?}", rel.version),
        ));
    }
    let sha = rel.sha256.trim().to_ascii_lowercase();
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid asagiri-forge release sha256 {:?}", rel.sha256),
        ));
    }
    rel.sha256 = sha;
    validate_feed_or_download_url(&rel.url, override_url.as_deref())?;
    Ok(rel)
}

/// Checks the remote release feed and caches any available update for `GET /asagiri/builder`.
pub fn check_update() -> io::Result<UpdateCheck> {
    let rel = fetch_latest_release()?;
    let active = best_binary();
    let current = active.as_ref().map(|b| b.version.clone());
    let update_available = match current.as_deref() {
        Some(cur) => crate::update::newer(&rel.version, cur),
        None => true,
    };
    {
        let mut cached = CACHED_UPDATE.lock().unwrap_or_else(|e| e.into_inner());
        *cached = if update_available {
            Some(CachedUpdate {
                version: rel.version.clone(),
                notes: rel.notes.clone(),
                notes_url: rel.notes_url.clone(),
                size: rel.size,
            })
        } else {
            None
        };
    }
    Ok(UpdateCheck {
        installed: active.is_some(),
        current,
        latest: rel.version,
        update_available,
        notes: rel.notes,
        notes_url: rel.notes_url,
        size: rel.size,
    })
}

struct StagingCleanup(PathBuf);

impl Drop for StagingCleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(target_os = "macos")]
fn macos_app_signing_requirement() -> Option<String> {
    let app = crate::update::app().ok()?;
    let out = Command::new("/usr/bin/codesign")
        .args(["-d", "-r", "-"])
        .arg(&app)
        .output()
        .ok()?;
    let req = String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("designated => ").map(str::trim))
        .filter(|r| !r.is_empty())?
        .to_owned();
    // Ad-hoc signatures report `cdhash H"..."` without an Apple/Developer ID certificate anchor.
    if !req.contains("anchor ") {
        return None;
    }
    // Helper executable `asagiri-forge` shares the Developer ID team anchor of `Asagiri.app`
    // while carrying its own binary identifier (`asagiri-forge` vs `dev.asagiri.app`).
    if let Some((_, anchor_part)) = req.split_once(" and anchor ") {
        Some(format!("anchor {anchor_part}"))
    } else {
        Some(req)
    }
}

#[cfg(not(target_os = "macos"))]
fn macos_app_signing_requirement() -> Option<String> {
    None
}

enum VerificationPolicy {
    Ed25519([u8; 32]),
    MacCodesign(#[cfg_attr(not(target_os = "macos"), allow(dead_code))] String),
    AllowUnsigned,
}

fn determine_verification_policy() -> io::Result<VerificationPolicy> {
    if let Some(raw_pk) = configured_public_key_raw() {
        return Ok(VerificationPolicy::Ed25519(parse_ed25519_public_key(&raw_pk)?));
    }
    if let Some(req) = macos_app_signing_requirement() {
        return Ok(VerificationPolicy::MacCodesign(req));
    }
    if env_truthy("ASAGIRI_FORGE_ALLOW_UNSIGNED") {
        return Ok(VerificationPolicy::AllowUnsigned);
    }
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        "refusing unverified asagiri-forge download: no ASAGIRI_FORGE_PUBLIC_KEY or signed app identity is configured",
    ))
}

/// Downloads, cryptographically verifies, stages, probes, and atomically
/// installs the latest `asagiri-forge` release, hot-swapping any live worker.
pub fn install_latest() -> io::Result<ForgeBinary> {
    let rel = fetch_latest_release()?;
    install_release(&rel)
}

pub fn install_release(rel: &ForgeRelease) -> io::Result<ForgeBinary> {
    let policy = determine_verification_policy()?;
    let forge_dir = forge_install_dir()?;
    fs::create_dir_all(&forge_dir)?;
    let staging = forge_dir.join(format!(".staging-{}", random_hex(12)?));
    fs::DirBuilder::new().mode(0o700).create(&staging)?;
    let _cleanup = StagingCleanup(staging.clone());

    let archive_path = staging.join("download.bin");
    let mut resp = http_agent_for(&rel.url)
        .get(&rel.url)
        .call()
        .map_err(|e| crate::update::format_ureq_call_error(&rel.url, e))?;
    let mut reader = resp.body_mut().with_config().limit(MAX_FORGE_DOWNLOAD + 1).reader();
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&archive_path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 << 10];
    let mut total = 0u64;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| crate::update_err::format_io_error(&rel.url, e, false))?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > MAX_FORGE_DOWNLOAD {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("asagiri-forge download exceeds {MAX_FORGE_DOWNLOAD} bytes"),
            ));
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n])?;
    }
    out.sync_all()?;
    drop(out);

    let got_sha: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !got_sha.eq_ignore_ascii_case(rel.sha256.trim()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("asagiri-forge download SHA-256 mismatch: expected {}, got {got_sha}", rel.sha256),
        ));
    }

    if let VerificationPolicy::Ed25519(pk) = &policy {
        let sig = decode_signature(&rel.signature)?;
        let bytes = fs::read(&archive_path)?;
        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, pk)
            .verify(&bytes, &sig)
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "asagiri-forge download failed Ed25519 signature verification",
                )
            })?;
    }

    let staged_bin = staging.join("asagiri-forge");
    extract_forge_binary(&archive_path, &staged_bin)?;
    let _ = fs::remove_file(&archive_path);
    fs::set_permissions(&staged_bin, fs::Permissions::from_mode(0o755))?;

    #[cfg(target_os = "macos")]
    if let VerificationPolicy::MacCodesign(req) = &policy {
        let ok = Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict"])
            .arg(format!("-R={req}"))
            .arg(&staged_bin)
            .status()?
            .success();
        if !ok {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "asagiri-forge update is not signed by Asagiri's Developer ID",
            ));
        }
    }

    let probed = probe_binary_uncached(&staged_bin).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "downloaded asagiri-forge failed `version --json` or protocol check",
        )
    })?;
    let want_version = rel.version.trim().trim_start_matches('v');
    if probed.version != want_version {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("downloaded asagiri-forge reported version {}, expected {want_version}", probed.version),
        ));
    }

    let bin_dir = forge_dir.join("bin");
    fs::create_dir_all(&bin_dir)?;
    let final_bin = bin_dir.join("asagiri-forge");
    let tmp_bin = bin_dir.join(format!(".asagiri-forge.new-{}", random_hex(8)?));
    fs::copy(&staged_bin, &tmp_bin)?;
    fs::set_permissions(&tmp_bin, fs::Permissions::from_mode(0o755))?;
    File::open(&tmp_bin)?.sync_all()?;
    fs::rename(&tmp_bin, &final_bin)?;
    let _ = File::open(&bin_dir).and_then(|d| d.sync_all());

    let ver_tmp = forge_dir.join(format!(".version.new-{}", random_hex(8)?));
    fs::write(&ver_tmp, format!("{}\n", probed.version))?;
    let _ = fs::rename(&ver_tmp, forge_dir.join("version"));

    #[cfg(all(target_os = "macos", not(test)))]
    update_macos_cli_symlink(&final_bin);

    invalidate_probe_cache();
    clear_cached_update();

    #[cfg(not(test))]
    if let Ok(state) = crate::daemon::state_dir()
        && worker_running(&state)
    {
        shutdown_worker_in(&state);
        // Immediately warm the hot-swapped worker so live status shows the new
        // version running; while Forge is off the old one is only stopped.
        if crate::daemon::forge_on() {
            let installed_meta = ForgeBinary {
                path: final_bin.clone(),
                version: probed.version.clone(),
                protocol: probed.protocol,
            };
            let _ = connect_worker_with(&installed_meta, &state);
        }
    }

    Ok(ForgeBinary {
        path: final_bin,
        version: probed.version,
        protocol: probed.protocol,
    })
}

#[cfg(all(target_os = "macos", not(test)))]
fn update_macos_cli_symlink(target: &Path) {
    let Ok(state) = crate::daemon::state_dir() else { return };
    if !target.starts_with(&state) {
        return;
    }
    let cli_bin = state.join("bin");
    if !cli_bin.is_dir() {
        return;
    }
    for name in ["asagiri-forge"] {
        let link = cli_bin.join(name);
        if let Ok(meta) = fs::symlink_metadata(&link) {
            if !meta.file_type().is_symlink() {
                continue;
            }
            if let Ok(existing) = fs::read_link(&link) {
                let s = existing.to_string_lossy();
                // Keep `~/.asagiri/bin/asagiri-forge -> Asagiri.app/Contents/MacOS/asagiri` (multicall)
                // and any external standalone binary untouched.
                if s.ends_with("/MacOS/asagiri")
                    || (!existing.starts_with(&state) && !s.contains("Asagiri.app"))
                {
                    continue;
                }
            }
        }
        let Ok(rnd) = random_hex(6) else { return };
        let tmp_link = cli_bin.join(format!(".{name}.lnk-{rnd}"));
        if std::os::unix::fs::symlink(target, &tmp_link).is_ok()
            && fs::rename(&tmp_link, &link).is_err()
        {
            let _ = fs::remove_file(&tmp_link);
        }
    }
}

fn extract_forge_binary(archive_path: &Path, dest: &Path) -> io::Result<()> {
    let mut head = [0u8; 4];
    let n = File::open(archive_path)?.read(&mut head)?;
    let is_gzip = n >= 2 && head[0] == 0x1f && head[1] == 0x8b;
    if !is_gzip {
        fs::copy(archive_path, dest)?;
        return Ok(());
    }
    let file = BufReader::with_capacity(256 << 10, File::open(archive_path)?);
    let mut gz = asagiri_zstd::CheckedGz::new(file);
    let mut found = false;
    {
        let mut archive = tar::Archive::new(&mut gz);
        for entry in archive.entries()? {
            let mut entry = entry?;
            if entry.header().entry_type() != tar::EntryType::Regular {
                continue;
            }
            let raw_path = entry.path()?;
            let clean = raw_path.to_str().unwrap_or_default().trim_start_matches("./");
            if matches!(clean, "asagiri-forge" | "bin/asagiri-forge") {
                let mut out = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o755)
                    .open(dest)?;
                let copied = io::copy(&mut (&mut entry).take(MAX_FORGE_DOWNLOAD + 1), &mut out)?;
                if copied > MAX_FORGE_DOWNLOAD {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "extracted asagiri-forge binary exceeds size cap",
                    ));
                }
                out.sync_all()?;
                found = true;
                break;
            }
        }
    }
    // Drain the remainder of the gzip stream so CheckedGz verifies CRC32 + ISIZE
    // and rejects trailing non-gzip bytes.
    io::copy(&mut gz, &mut io::sink())?;
    if !found {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "asagiri-forge archive contained no regular `asagiri-forge` or `bin/asagiri-forge` entry",
        ));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) static TEST_ENV_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair as _};
    use std::net::TcpListener;

    fn write_mock_forge(dir: &Path, name: &str, version: &str) -> PathBuf {
        let p = dir.join(name);
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = \"version\" ] && [ \"$2\" = \"--json\" ]; then\n  printf '{{\"name\":\"asagiri-forge\",\"version\":\"{version}\",\"protocol\":1}}\\n'\n  exit 0\nfi\nexit 1\n"
        );
        fs::write(&p, script).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    fn make_tgz(entry_name: &str, contents: &[u8]) -> Vec<u8> {
        let mut tar_buf = Vec::new();
        {
            let mut b = tar::Builder::new(&mut tar_buf);
            let mut h = tar::Header::new_gnu();
            h.set_entry_type(tar::EntryType::Regular);
            h.set_mode(0o755);
            h.set_size(contents.len() as u64);
            h.set_cksum();
            b.append_data(&mut h, entry_name, contents).unwrap();
            b.finish().unwrap();
        }
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(&tar_buf).unwrap();
        gz.finish().unwrap()
    }

    fn serve_feed_and_archive(feed_body: String, archive: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut req = [0u8; 2048];
                let n = stream.read(&mut req).unwrap_or(0);
                let head = String::from_utf8_lossy(&req[..n]);
                if head.starts_with("GET /feed.json") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        feed_body.len(),
                        feed_body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else if head.starts_with("GET /asagiri-forge.tar.gz") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        archive.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.write_all(&archive);
                } else {
                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                }
                let _ = stream.flush();
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn picks_highest_version_and_verifies_ed25519_signed_update_while_refusing_unsigned() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Beside the test binary: /tmp is mounted noexec in CI and the QEMU run.
        let tmp = std::env::current_exe().unwrap().parent().unwrap().join(format!("asagiri-forge-mgr-{}", random_hex(6).unwrap()));
        fs::create_dir_all(&tmp).unwrap();

        let b1 = probe_binary_uncached(&write_mock_forge(&tmp, "f1", "0.1.1")).unwrap();
        let b2 = probe_binary_uncached(&write_mock_forge(&tmp, "f2", "0.2.0")).unwrap();
        let b3 = probe_binary_uncached(&write_mock_forge(&tmp, "f3", "0.1.9")).unwrap();
        assert_eq!(pick_highest([b1, b2, b3]).unwrap().version, "0.2.0");

        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let other_pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let other_kp = Ed25519KeyPair::from_pkcs8(other_pkcs8.as_ref()).unwrap();

        let script = b"#!/bin/sh\nif [ \"$1\" = \"version\" ] && [ \"$2\" = \"--json\" ]; then\n  printf '{\"name\":\"asagiri-forge\",\"version\":\"0.3.2\",\"protocol\":1}\\n'\n  exit 0\nfi\nexit 1\n";
        let archive = make_tgz("bin/asagiri-forge", script);
        let sha256: String = Sha256::digest(&archive).iter().map(|b| format!("{b:02x}")).collect();
        let good_sig = b64::encode(kp.sign(&archive).as_ref());
        let bad_sig = b64::encode(other_kp.sign(&archive).as_ref());
        let pub_hex: String = kp.public_key().as_ref().iter().map(|b| format!("{b:02x}")).collect();

        // Placeholder port patched via two-step listener or relative URL — let's bind feed server with exact port:
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        // Use serve_feed_and_archive with placeholder replacement:
        let archive_clone = archive.clone();
        let sha_clone = sha256.clone();
        let l2 = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l2.local_addr().unwrap());
        let feed_good = json!({
            "version": "0.3.2",
            "url": format!("{base}/asagiri-forge.tar.gz"),
            "sha256": sha_clone,
            "signature": good_sig,
            "notes": "Faster builds",
        })
        .to_string();
        let feed_bad_sig = json!({
            "version": "0.3.2",
            "url": format!("{base}/asagiri-forge.tar.gz"),
            "sha256": sha256,
            "signature": bad_sig,
        })
        .to_string();
        let feed_unsigned = json!({
            "version": "0.3.2",
            "url": format!("{base}/asagiri-forge.tar.gz"),
            "sha256": sha256,
        })
        .to_string();
        let mode = std::sync::Arc::new(Mutex::new(feed_unsigned));
        let mode_srv = std::sync::Arc::clone(&mode);
        std::thread::spawn(move || {
            for stream in l2.incoming().flatten() {
                let mut stream = stream;
                let mut req = [0u8; 2048];
                let n = stream.read(&mut req).unwrap_or(0);
                let head = String::from_utf8_lossy(&req[..n]);
                if head.starts_with("GET /feed.json") {
                    let body = mode_srv.lock().unwrap().clone();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        archive_clone.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.write_all(&archive_clone);
                }
                let _ = stream.flush();
            }
        });
        let _ = addr;

        let install_dir = tmp.join("forge-install");
        // SAFETY: serialized under ENV_LOCK in unit tests.
        unsafe {
            std::env::set_var("ASAGIRI_FORGE_DIR", &install_dir);
            std::env::set_var("ASAGIRI_FORGE_UPDATE_URL", format!("{base}/feed.json"));
            std::env::set_var("ASAGIRI_FORGE_ALLOW_LOOPBACK_HTTP", "1");
            std::env::remove_var("ASAGIRI_FORGE_PUBLIC_KEY");
            std::env::remove_var("ASAGIRI_FORGE_ALLOW_UNSIGNED");
        }

        // 1. Unsigned remote install without ASAGIRI_FORGE_PUBLIC_KEY or Developer ID must be refused!
        let err = install_latest().unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied, "expected refusal: {err}");

        // 2. Wrong Ed25519 signature must be refused!
        *mode.lock().unwrap() = feed_bad_sig;
        unsafe {
            std::env::set_var("ASAGIRI_FORGE_PUBLIC_KEY", &pub_hex);
            std::env::remove_var("ASAGIRI_FORGE_ALLOW_LOOPBACK_HTTP");
        }
        let err = install_latest().unwrap_err();
        assert!(err.to_string().contains("Ed25519") || err.kind() == io::ErrorKind::PermissionDenied, "{err}");
        assert!(!install_dir.join("bin/asagiri-forge").exists());

        // 3. Valid Ed25519 signature installs atomically and verifies `version --json`!
        *mode.lock().unwrap() = feed_good;
        let installed = install_latest().unwrap();
        assert_eq!(installed.version, "0.3.2");
        assert_eq!(installed.path, install_dir.join("bin/asagiri-forge"));
        assert_eq!(fs::read_to_string(install_dir.join("version")).unwrap().trim(), "0.3.2");

        unsafe {
            std::env::remove_var("ASAGIRI_FORGE_PUBLIC_KEY");
            std::env::remove_var("ASAGIRI_FORGE_UPDATE_URL");
            std::env::remove_var("ASAGIRI_FORGE_DIR");
        }
        let _ = serve_feed_and_archive;
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn live_worker_ping_cache_and_hot_swap() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_bin = std::env::var_os("ASAGIRI_FORGE_BIN");
        let default_bin = Path::new("/private/tmp/asagiri-target-forge-bin/release/asagiri-forge");
        let forge_bin = env_nonempty("ASAGIRI_FORGE_BIN")
            .map(PathBuf::from)
            .unwrap_or_else(|| default_bin.to_path_buf());
        if !forge_bin.is_file() {
            eprintln!("skipped: no prebuilt asagiri-forge at {}", forge_bin.display());
            return;
        }
        let probed = probe_binary_uncached(&forge_bin).expect("valid asagiri-forge binary");
        // Exercise the >96 byte socket_path fallback as well!
        let deep_state = std::env::temp_dir()
            .join(format!("asagiri-forge-live-worker-{}-{}", "very-long-segment-".repeat(5), random_hex(4).unwrap()));
        fs::create_dir_all(&deep_state).unwrap();
        let sock_path = socket_path(&deep_state).unwrap();
        assert!(sock_path.as_os_str().len() <= 96, "short fallback socket: {}", sock_path.display());

        let sock = connect_worker_with(&probed, &deep_state).unwrap();
        let pong = ping_stream(&sock, Some(Duration::from_secs(2))).unwrap();
        assert_eq!(pong["version"].as_str(), Some(probed.version.as_str()));
        assert_eq!(pong["protocol"].as_u64(), Some(1));
        drop(sock);
        assert!(worker_running(&deep_state));

        unsafe {
            std::env::set_var("ASAGIRI_FORGE_BIN", &forge_bin);
        }
        let (entries, retired) = cache_records(&deep_state).unwrap();
        assert!(entries.is_empty() && retired.is_empty());

        shutdown_worker_in(&deep_state);
        assert!(!worker_running(&deep_state));
        unsafe {
            match prev_bin {
                Some(v) => std::env::set_var("ASAGIRI_FORGE_BIN", v),
                None => std::env::remove_var("ASAGIRI_FORGE_BIN"),
            }
        }
        if let Some(parent) = sock_path.parent()
            && parent != deep_state.join("build")
        {
            let _ = fs::remove_dir_all(parent);
        }
        let _ = fs::remove_dir_all(&deep_state);
    }

    #[test]
    fn standalone_binary_trust_and_multicall_skip_guards() {
        let tmp = std::env::temp_dir().join(format!("asagiri-forge-trust-{}", random_hex(6).unwrap()));
        fs::create_dir_all(&tmp).unwrap();

        let good = write_mock_forge(&tmp, "asagiri-forge", "0.2.0");
        assert!(trusted_standalone_binary(&good, false));

        // Group/world-writable binary must never be executed.
        fs::set_permissions(&good, fs::Permissions::from_mode(0o775)).unwrap();
        assert!(!trusted_standalone_binary(&good, false));
        fs::set_permissions(&good, fs::Permissions::from_mode(0o777)).unwrap();
        assert!(!trusted_standalone_binary(&good, true));
        fs::set_permissions(&good, fs::Permissions::from_mode(0o755)).unwrap();

        // Symlink to `asagiri` multicall binary must not be probed as standalone asagiri-forge.
        let fake_asagiri = tmp.join("asagiri");
        fs::write(&fake_asagiri, b"#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&fake_asagiri, fs::Permissions::from_mode(0o755)).unwrap();
        let link = tmp.join("asagiri-forge-link");
        std::os::unix::fs::symlink(&fake_asagiri, &link).unwrap();
        assert!(is_asagiri_multicall(&link));
        assert!(probe_binary(&link).is_none());

        let _ = fs::remove_dir_all(&tmp);
    }

    fn spawn_connect_proxy() -> (u16, std::sync::Arc<Mutex<Vec<String>>>) {
        use std::io::BufRead as _;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let seen_srv = std::sync::Arc::clone(&seen);
        std::thread::spawn(move || {
            for client in listener.incoming().flatten() {
                let seen_conn = std::sync::Arc::clone(&seen_srv);
                std::thread::spawn(move || {
                    let Ok(mut client_write) = client.try_clone() else { return };
                    let mut reader = BufReader::new(client);
                    let mut req_line = String::new();
                    if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
                        return;
                    }
                    loop {
                        let mut h = String::new();
                        if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                            break;
                        }
                    }
                    let mut parts = req_line.split_whitespace();
                    if parts.next() != Some("CONNECT") {
                        let _ = client_write.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nConnection: close\r\n\r\n");
                        return;
                    }
                    let Some(target) = parts.next().map(str::to_owned) else { return };
                    seen_conn.lock().unwrap().push(target.clone());
                    let Ok(mut upstream) = std::net::TcpStream::connect(&target) else {
                        let _ = client_write.write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n");
                        return;
                    };
                    if client_write.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").is_err() {
                        return;
                    }
                    let buffered = reader.buffer().to_vec();
                    if !buffered.is_empty() && upstream.write_all(&buffered).is_err() {
                        return;
                    }
                    let mut client_read = reader.into_inner();
                    let Ok(mut upstream_read) = upstream.try_clone() else { return };
                    let t = std::thread::spawn(move || {
                        let _ = io::copy(&mut upstream_read, &mut client_write);
                        let _ = client_write.shutdown(std::net::Shutdown::Write);
                    });
                    let _ = io::copy(&mut client_read, &mut upstream);
                    let _ = upstream.shutdown(std::net::Shutdown::Write);
                    let _ = t.join();
                });
            }
        });
        (port, seen)
    }

    #[test]
    fn honours_relayed_daemon_proxy_custom_settings_no_proxy_and_cli_env() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::daemon::proxy::reset_for_test();
        // Beside the test binary: the downloaded asagiri-forge is run, and /tmp
        // may be noexec (the Linux CI's --tmpfs /tmp is).
        let tmp = std::env::current_exe().unwrap().parent().unwrap().join(format!("asagiri-forge-proxy-{}", random_hex(6).unwrap()));
        fs::create_dir_all(&tmp).unwrap();

        let prev_vars: Vec<(&str, Option<std::ffi::OsString>)> = [
            "ASAGIRI_FORGE_DIR",
            "ASAGIRI_FORGE_BIN",
            "ASAGIRI_FORGE_UPDATE_URL",
            "ASAGIRI_FORGE_PUBLIC_KEY",
            "ASAGIRI_FORGE_ALLOW_LOOPBACK_HTTP",
            "ALL_PROXY",
            "all_proxy",
            "HTTPS_PROXY",
            "https_proxy",
            "HTTP_PROXY",
            "http_proxy",
            "NO_PROXY",
            "no_proxy",
        ]
        .into_iter()
        .map(|k| (k, std::env::var_os(k)))
        .collect();

        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let pub_hex: String = kp.public_key().as_ref().iter().map(|b| format!("{b:02x}")).collect();

        let script = b"#!/bin/sh\nif [ \"$1\" = \"version\" ] && [ \"$2\" = \"--json\" ]; then\n  printf '{\"name\":\"asagiri-forge\",\"version\":\"0.4.1\",\"protocol\":1}\\n'\n  exit 0\nfi\nexit 1\n";
        let archive = make_tgz("bin/asagiri-forge", script);
        let sha256: String = Sha256::digest(&archive).iter().map(|b| format!("{b:02x}")).collect();
        let sig = b64::encode(kp.sign(&archive).as_ref());

        let origin = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin_addr = origin.local_addr().unwrap();
        let origin_port = origin_addr.port();
        let base = format!("http://{origin_addr}");
        let feed_body = json!({
            "version": "0.4.1",
            "url": format!("{base}/asagiri-forge.tar.gz"),
            "sha256": sha256,
            "signature": sig,
            "notes": "Proxy support",
        })
        .to_string();
        let archive_srv = archive.clone();
        std::thread::spawn(move || {
            for mut stream in origin.incoming().flatten() {
                let mut req = [0u8; 2048];
                let n = stream.read(&mut req).unwrap_or(0);
                let head = String::from_utf8_lossy(&req[..n]);
                if head.starts_with("GET /feed.json") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{feed_body}",
                        feed_body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else if head.starts_with("GET /asagiri-forge.tar.gz") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        archive_srv.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.write_all(&archive_srv);
                } else {
                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                }
                let _ = stream.flush();
            }
        });

        // Reserve a guaranteed-closed port to stand in for Windows' unreachable 127.0.0.1:7890 inside WSL2.
        let dead_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_port = dead_listener.local_addr().unwrap().port();
        drop(dead_listener);

        let (relay_port, relay_seen) = spawn_connect_proxy();
        let (custom_port, custom_seen) = spawn_connect_proxy();
        let (env_port, env_seen) = spawn_connect_proxy();

        let install_dir = tmp.join("forge-install");
        // SAFETY: serialized under `TEST_ENV_LOCK` in unit tests.
        unsafe {
            for k in ["ALL_PROXY", "all_proxy", "HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "NO_PROXY", "no_proxy", "ASAGIRI_FORGE_BIN"] {
                std::env::remove_var(k);
            }
            std::env::set_var("ASAGIRI_FORGE_DIR", &install_dir);
            std::env::set_var("ASAGIRI_FORGE_UPDATE_URL", format!("{base}/feed.json"));
            std::env::set_var("ASAGIRI_FORGE_PUBLIC_KEY", &pub_hex);
        }

        // 1. Relayed Windows/daemon proxy (`set_host` + `set_relay`) with env vars unset:
        //    routes feed check, archive install, and `tools::download` through `relay_port`.
        crate::daemon::proxy::set_host(crate::daemon::proxy::Effective {
            http: Some(format!("http://127.0.0.1:{dead_port}")),
            https: Some(format!("http://127.0.0.1:{dead_port}")),
            no_proxy: vec![],
            pac: false,
        });
        crate::daemon::proxy::set_relay(HashMap::from([(dead_port, relay_port)]));
        assert_eq!(
            crate::daemon::proxy::effective_dialled().https.as_deref(),
            Some(format!("http://127.0.0.1:{relay_port}").as_str())
        );

        let chk = check_update().unwrap();
        assert_eq!(chk.latest, "0.4.1");
        let installed = install_latest().unwrap();
        assert_eq!(installed.version, "0.4.1");
        let tool_dest = tmp.join("tool.tgz");
        crate::tools::download(&crate::tools::agent(), &format!("{base}/asagiri-forge.tar.gz"), &tool_dest, &mut |_| {}).unwrap();
        assert_eq!(fs::read(&tool_dest).unwrap(), archive);
        let relayed = relay_seen.lock().unwrap().clone();
        assert_eq!(
            relayed,
            vec![origin_addr.to_string(), origin_addr.to_string(), origin_addr.to_string(), origin_addr.to_string()],
            "check_update, install_latest (feed + archive), and tools::download must all tunnel through the WSL relay: {relayed:?}"
        );

        // 2. Custom proxy in Settings -> Network routes feed check and archive install through `custom_port`.
        crate::daemon::proxy::reset_for_test();
        let proxy_json = tmp.join("proxy.json");
        crate::daemon::proxy::set_test_path(Some(proxy_json.clone()));
        crate::daemon::proxy::save(&json!({
            "mode": "custom",
            "http": format!("127.0.0.1:{custom_port}"),
            "https": format!("http://127.0.0.1:{custom_port}"),
            "no_proxy": "",
            "containers": false,
        }))
        .unwrap();
        let _ = fs::remove_dir_all(&install_dir);
        invalidate_probe_cache();
        assert_eq!(check_update().unwrap().latest, "0.4.1");
        assert_eq!(install_latest().unwrap().version, "0.4.1");
        assert_eq!(custom_seen.lock().unwrap().len(), 3, "feed check + install feed + archive through custom proxy");

        // 3. `no_proxy` matching target host (both `host:port` and bare host) bypasses a dead proxy.
        for rule in [format!("127.0.0.1:{origin_port}"), "127.0.0.1".to_owned()] {
            crate::daemon::proxy::save(&json!({
                "mode": "custom",
                "http": format!("http://127.0.0.1:{dead_port}"),
                "https": format!("http://127.0.0.1:{dead_port}"),
                "no_proxy": format!("example.corp, {rule}"),
                "containers": false,
            }))
            .unwrap();
            assert_eq!(check_update().unwrap().latest, "0.4.1", "no_proxy rule {rule} must bypass dead proxy");
        }
        // Non-matching port in `no_proxy` must NOT bypass the proxy (so dead_port fails).
        crate::daemon::proxy::save(&json!({
            "mode": "custom",
            "http": format!("http://127.0.0.1:{dead_port}"),
            "https": format!("http://127.0.0.1:{dead_port}"),
            "no_proxy": format!("127.0.0.1:{}", origin_port.wrapping_add(1)),
            "containers": false,
        }))
        .unwrap();
        assert!(check_update().is_err(), "non-matching host:port in no_proxy must still use proxy");

        // 4. Settings -> Network `"mode": "none"` overrides `HTTPS_PROXY` from the environment.
        unsafe {
            std::env::set_var("HTTPS_PROXY", format!("http://127.0.0.1:{dead_port}"));
            std::env::set_var("HTTP_PROXY", format!("http://127.0.0.1:{dead_port}"));
        }
        crate::daemon::proxy::save(&json!({
            "mode": "none",
            "http": "",
            "https": "",
            "no_proxy": "",
            "containers": false,
        }))
        .unwrap();
        assert_eq!(check_update().unwrap().latest, "0.4.1", "mode=none must disable env proxy");

        // 5. Standalone CLI path (no daemon proxy state) honours `HTTPS_PROXY` and `NO_PROXY` from env.
        crate::daemon::proxy::reset_for_test();
        unsafe {
            std::env::set_var("HTTPS_PROXY", format!("http://127.0.0.1:{env_port}"));
            std::env::set_var("HTTP_PROXY", format!("http://127.0.0.1:{env_port}"));
            std::env::remove_var("NO_PROXY");
        }
        let _ = fs::remove_dir_all(&install_dir);
        invalidate_probe_cache();
        assert_eq!(check_update().unwrap().latest, "0.4.1");
        assert_eq!(install_latest().unwrap().version, "0.4.1");
        assert_eq!(env_seen.lock().unwrap().len(), 3, "standalone CLI must honour HTTPS_PROXY/HTTP_PROXY");

        unsafe {
            std::env::set_var("HTTPS_PROXY", format!("http://127.0.0.1:{dead_port}"));
            std::env::set_var("HTTP_PROXY", format!("http://127.0.0.1:{dead_port}"));
            std::env::set_var("NO_PROXY", format!("localhost,127.0.0.1:{origin_port}"));
        }
        assert_eq!(check_update().unwrap().latest, "0.4.1", "standalone CLI must honour NO_PROXY");

        crate::daemon::proxy::reset_for_test();
        unsafe {
            for (k, v) in prev_vars {
                match v {
                    Some(val) => std::env::set_var(k, val),
                    None => std::env::remove_var(k),
                }
            }
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    /// Lead s3a item f: while Forge is off nothing starts `asagiri-forge`, not
    /// the step-cache reads and prunes, with a step cache on disk; a worker
    /// that already runs is still used.
    #[test]
    fn no_forge_worker_is_started_while_forge_is_off() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Beside the test binary: the fake runs if anything starts it.
        let tmp = std::env::current_exe().unwrap().parent().unwrap().join(format!("asagiri-forge-off-{}", random_hex(6).unwrap()));
        let state = tmp.join("state");
        fs::create_dir_all(state.join("build/steps")).unwrap();
        let marker = tmp.join("forge-was-run");
        let fake = tmp.join("asagiri-forge");
        fs::write(&fake, format!("#!/bin/sh\necho \"$*\" >> '{}'\nexit 1\n", marker.display())).unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
        let prev: Vec<_> = ["ASAGIRI_FORGE_BIN", "ASAGIRI_NATIVE_BUILD"].into_iter().map(|k| (k, std::env::var_os(k))).collect();
        // SAFETY: serialized under TEST_ENV_LOCK. ASAGIRI_NATIVE_BUILD=0 is Forge off.
        unsafe {
            std::env::set_var("ASAGIRI_FORGE_BIN", &fake);
            std::env::set_var("ASAGIRI_NATIVE_BUILD", "0");
        }
        invalidate_probe_cache();

        // What buildcache's WorkerSteps (Storage, `docker system df`, build
        // prune) and the engine's blob prune call.
        assert!(matches!(connect_worker(&state), Err(ConnectError::Io(e)) if e.to_string() == FORGE_OFF_NOT_STARTED));
        assert_eq!(cache_records(&state).unwrap_err().to_string(), FORGE_OFF_NOT_STARTED);
        assert_eq!(cache_prune(&state, &["k".into()], &[]).unwrap_err().to_string(), FORGE_OFF_NOT_STARTED);
        assert!(!marker.exists(), "asagiri-forge was run: {}", fs::read_to_string(&marker).unwrap_or_default());
        assert!(!worker_running(&state));

        // A worker already running (this binary's mock) is used, not replaced.
        let sock_path = socket_path(&state).unwrap();
        let mut worker = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "forge_mgr::tests::mock_forge_worker", "--test-threads=1"])
            .env("ASAGIRI_TEST_MOCK_FORGE_SOCKET", &sock_path)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !worker_running(&state) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(connect_worker(&state).is_ok(), "the running worker is used");
        assert!(!marker.exists(), "asagiri-forge was run: {}", fs::read_to_string(&marker).unwrap_or_default());
        shutdown_worker_in(&state);
        let _ = worker.wait();

        // SAFETY: as above.
        unsafe {
            for (k, v) in prev {
                match v {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
        }
        invalidate_probe_cache();
        let _ = fs::remove_dir_all(&tmp);
    }

    /// The mock `asagiri-forge worker` of worker_does_not_inherit_listening_sockets
    /// and no_forge_worker_is_started_while_forge_is_off, run as this test binary: answers ping and shutdown on its socket. Does
    /// nothing in an ordinary test run.
    #[test]
    fn mock_forge_worker() {
        let Some(sock_path) = std::env::var_os("ASAGIRI_TEST_MOCK_FORGE_SOCKET") else { return };
        let _ = fs::remove_file(&sock_path);
        let srv = std::os::unix::net::UnixListener::bind(&sock_path).unwrap();
        for conn in srv.incoming() {
            let Ok(conn) = conn else { continue };
            while let Ok(Some((msg, _))) = forge_rpc::recv_frame(&conn) {
                match msg["op"].as_str() {
                    Some("ping") => {
                        let _ = forge_rpc::send_frame(&conn, &json!({"ok": true, "protocol": 1, "version": "0.9.9"}), &[]);
                    }
                    Some("shutdown") => {
                        let _ = forge_rpc::send_frame(&conn, &json!({"ok": true}), &[]);
                        return;
                    }
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn worker_does_not_inherit_listening_sockets() {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        use std::os::unix::fs::PermissionsExt;

        // Run in an isolated subprocess so stripping FD_CLOEXEC from `raw_listener`
        // cannot race with unrelated tests spawning subprocesses on parallel threads.
        const CHILD: &str = "ASAGIRI_TEST_FORGE_FD_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let status = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "forge_mgr::tests::worker_does_not_inherit_listening_sockets",
                    "--test-threads=1",
                ])
                .env(CHILD, "1")
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }

        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!("asagiri-forge-fd-{}", random_hex(6).unwrap()));
        fs::create_dir_all(&tmp).unwrap();

        let mock_bin = tmp.join("mock-asagiri-forge");
        let worker_py = r#"#!/usr/bin/env python3
import json, os, socket, struct, sys
args = sys.argv[1:]
if args == ["version", "--json"]:
    print(json.dumps({"name": "asagiri-forge", "version": "0.9.9", "protocol": 1}))
    sys.exit(0)
sock_path = args[args.index("--socket") + 1]
try:
    os.unlink(sock_path)
except FileNotFoundError:
    pass
srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
srv.bind(sock_path)
srv.listen(8)
running = True
while running:
    conn, _ = srv.accept()
    with conn:
        while True:
            hdr = conn.recv(4)
            if len(hdr) < 4:
                break
            (n,) = struct.unpack("<I", hdr)
            buf = b""
            while len(buf) < n:
                chunk = conn.recv(n - len(buf))
                if not chunk:
                    break
                buf += chunk
            msg = json.loads(buf.decode())
            op = msg.get("op")
            if op == "ping":
                rep = json.dumps({"ok": True, "protocol": 1, "version": "0.9.9"}).encode()
                conn.sendall(struct.pack("<I", len(rep)) + rep)
            elif op == "shutdown":
                rep = json.dumps({"ok": True}).encode()
                conn.sendall(struct.pack("<I", len(rep)) + rep)
                running = False
                break
"#;
        fs::write(&mock_bin, worker_py).unwrap();
        fs::set_permissions(&mock_bin, fs::Permissions::from_mode(0o755)).unwrap();

        // Create a raw TCP listener deliberately stripped of FD_CLOEXEC.
        let (raw_listener, port) = unsafe {
            let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
            assert!(fd >= 0);
            let owned = OwnedFd::from_raw_fd(fd);
            let one: libc::c_int = 1;
            libc::setsockopt(
                owned.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_REUSEADDR,
                (&one as *const libc::c_int).cast(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            );
            let mut sin: libc::sockaddr_in = std::mem::zeroed();
            sin.sin_family = libc::AF_INET as libc::sa_family_t;
            sin.sin_addr.s_addr = u32::from_ne_bytes([127, 0, 0, 1]);
            #[cfg(target_os = "macos")]
            {
                sin.sin_len = std::mem::size_of::<libc::sockaddr_in>() as u8;
            }
            assert_eq!(
                libc::bind(
                    owned.as_raw_fd(),
                    (&sin as *const libc::sockaddr_in).cast(),
                    std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
                ),
                0
            );
            assert_eq!(libc::listen(owned.as_raw_fd(), 8), 0);
            assert_eq!(libc::fcntl(owned.as_raw_fd(), libc::F_SETFD, 0), 0);
            let mut bound: libc::sockaddr_in = std::mem::zeroed();
            let mut len = std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t;
            assert_eq!(
                libc::getsockname(owned.as_raw_fd(), (&mut bound as *mut libc::sockaddr_in).cast(), &mut len),
                0
            );
            (owned, u16::from_be(bound.sin_port))
        };

        let bin = probe_binary_uncached(&mock_bin).expect("probe mock asagiri-forge");
        let state_dir = tmp.join("state");
        fs::create_dir_all(&state_dir).unwrap();
        let rpc_sock = connect_worker_with(&bin, &state_dir).expect("spawn mock asagiri-forge worker");
        drop(rpc_sock);

        // Drop the parent's listener while the spawned asagiri-forge worker stays alive (#1089).
        drop(raw_listener);
        assert!(worker_running(&state_dir), "asagiri-forge worker must still be running");

        let rebound = TcpListener::bind(("127.0.0.1", port))
            .expect("published port must rebind cleanly while asagiri-forge worker stays alive");
        drop(rebound);

        shutdown_worker_in(&state_dir);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn fetch_latest_release_formats_blocked_tls_handshake_and_preserves_http_500() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_url = std::env::var_os("ASAGIRI_FORGE_UPDATE_URL");
        let prev_allow = std::env::var_os("ASAGIRI_FORGE_ALLOW_LOOPBACK_HTTP");

        // 1. Corrupted TLS handshake (0xff bytes injected before ServerHello).
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(&[0xffu8; 256]);
                let _ = stream.flush();
            }
        });
        unsafe {
            std::env::set_var("ASAGIRI_FORGE_UPDATE_URL", format!("https://{addr}/latest-forge.json"));
        }
        let err = fetch_latest_release().unwrap_err();
        assert_eq!(
            err.to_string(),
            "Couldn't reach 127.0.0.1: the connection was interrupted before a secure session started. A firewall, VPN or web filter may be blocking it."
        );

        // 2. HTTP 500 stays a distinct HTTP status error.
        let http_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let http_addr = http_listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = http_listener.accept() {
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                let _ = stream.flush();
            }
        });
        unsafe {
            std::env::set_var("ASAGIRI_FORGE_UPDATE_URL", format!("http://{http_addr}/latest-forge.json"));
            std::env::set_var("ASAGIRI_FORGE_ALLOW_LOOPBACK_HTTP", "1");
        }
        let http_err = fetch_latest_release().unwrap_err();
        assert!(http_err.to_string().contains("500"), "expected HTTP 500, got {http_err}");

        unsafe {
            match prev_url {
                Some(v) => std::env::set_var("ASAGIRI_FORGE_UPDATE_URL", v),
                None => std::env::remove_var("ASAGIRI_FORGE_UPDATE_URL"),
            }
            match prev_allow {
                Some(v) => std::env::set_var("ASAGIRI_FORGE_ALLOW_LOOPBACK_HTTP", v),
                None => std::env::remove_var("ASAGIRI_FORGE_ALLOW_LOOPBACK_HTTP"),
            }
        }
    }
}
