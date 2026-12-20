//! Asagiri's images as a registry, for its BuildKit: `FROM myapp:dev` (an
//! image built or loaded here, never pushed) works as it does with Docker.
//!
//! A read-only registry API on 127.0.0.1, which containers reach at
//! host.docker.internal. buildkitd.toml names it as a mirror of every
//! registry Asagiri has images from; a mirror that answers 404 is skipped, so
//! anything not here comes from the registry itself. A tag a registry
//! published is not answered here even when Asagiri holds it: the registry,
//! not this machine, knows which platforms it has (see `lookup`).
//! Paths carry a secret
//! (`/v2/<token>/<registry>/<repo>/…`), so other local users can't read
//! images through it. Manifests are made from the store's records (layers,
//! config), the same bytes for the same image every time.

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use serde_json::{Value, json};

use asagiri_image::{Image, Reference};

use super::engine::Engine;

/// Tried first, so a builder started by buildx after a daemon restart still
/// finds the mirror its config names.
const PORT: u16 = 47_391;
const DEV_PORT: u16 = 47_392;
const MAX_MIRROR_WORKERS: usize = 128;

#[derive(Clone, Copy)]
struct MirrorListen {
    port: u16,
}

static LISTENING: OnceLock<Option<MirrorListen>> = OnceLock::new();
static CURRENT_ENGINE: Mutex<Weak<Engine>> = Mutex::new(Weak::new());
static ACTIVE_WORKERS: AtomicUsize = AtomicUsize::new(0);

/// The listener on the default bridge's gateway: at most one, for the
/// gateway the bridge has now.
#[cfg(target_os = "linux")]
static BRIDGE_LISTENERS: Mutex<Vec<BridgeListener>> = Mutex::new(Vec::new());

#[cfg(target_os = "linux")]
struct BridgeListener {
    gateway: [u8; 4],
    /// The same socket `serve_until` accepts on, to shut it down.
    socket: TcpListener,
    stop: Arc<AtomicBool>,
}

#[cfg(target_os = "linux")]
impl BridgeListener {
    /// Stops accepting: the serving thread ends and the socket closes.
    fn close(self) {
        use std::os::fd::AsRawFd;
        self.stop.store(true, Ordering::Release);
        // SAFETY: shutdown on a socket this handle owns; it wakes the
        // thread blocked in accept on the same socket.
        unsafe { libc::shutdown(self.socket.as_raw_fd(), libc::SHUT_RDWR) };
    }
}

#[cfg(target_os = "linux")]
fn ensure_bridge_gateway(gateway: [u8; 4], port: u16) -> bool {
    let mut bound = BRIDGE_LISTENERS.lock().unwrap_or_else(|e| e.into_inner());
    if bound.iter().any(|b| b.gateway == gateway) {
        return true;
    }
    // The bridge settled on another subnet: nothing keeps listening on a
    // gateway address Asagiri no longer has (IP_FREEBIND would let it
    // answer there if another interface took that address).
    for old in bound.drain(..) {
        old.close();
    }
    match bind_freely(gateway, port).and_then(|l| Ok((l.try_clone()?, l))) {
        Ok((socket, l)) => {
            let stop = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&stop);
            if std::thread::Builder::new().name("asa-build-mirro".into()).spawn(move || serve_until(l, &flag)).is_ok() {
                bound.push(BridgeListener { gateway, socket, stop });
                return true;
            }
            false
        }
        Err(e) => {
            crate::diag::warn!("image mirror not on the bridge; builds pull from registries", error = e);
            false
        }
    }
}

struct WorkerGuard;

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        ACTIVE_WORKERS.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The mirror's secret path segment, kept in the state directory so it
/// survives restarts (the builder's config keeps naming it).
fn token() -> String {
    static TOKEN: OnceLock<String> = OnceLock::new();
    TOKEN
        .get_or_init(|| {
            let path = super::state_dir().ok().map(|d| d.join("build-mirror-token"));
            if let Some(t) = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| t.trim().to_owned()).filter(|t| t.len() == 32) {
                return t;
            }
            let t = super::engine::random_hex(16);
            if let Some(p) = path {
                let _ = save_token(&p, &t);
            }
            t
        })
        .clone()
}

/// Writes the token readable by its owner only from the moment the file
/// exists: written and then chmod-ed, it was the umask's 0644 in between,
/// and other local users could read it there.
fn save_token(path: &std::path::Path, token: &str) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    // One already there (not a valid token) is replaced, mode and all.
    let _ = std::fs::remove_file(path);
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?.write_all(token.as_bytes())
}

/// The port the mirror listens on, on this computer's loopback, once it does.
pub fn port() -> Option<u16> {
    LISTENING.get().copied().flatten().map(|l| l.port)
}

/// Reserves the loopback listener (once) and returns its port. The daemon
/// calls it before `Engine::boot`, so a Linux host agent is told
/// `mirror-port` at boot; `start` gives the listener its engine afterwards.
pub fn init_listener() -> Option<u16> {
    LISTENING
        .get_or_init(|| {
            let wanted = if crate::flavor::dev() { DEV_PORT } else { PORT };
            let listener = TcpListener::bind(("127.0.0.1", wanted)).or_else(|_| TcpListener::bind(("127.0.0.1", 0))).ok()?;
            let port = listener.local_addr().ok()?.port();
            std::thread::Builder::new().name("asa-build-mirro".into()).spawn(move || serve(listener)).ok()?;
            crate::diag::info!("image mirror for builds", port = port);
            Some(MirrorListen { port })
        })
        .map(|l| l.port)
}

/// Starts the server (at the daemon's start: a listening socket costs
/// nothing while no build asks).
pub fn start(engine: &Arc<Engine>) {
    *CURRENT_ENGINE.lock().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(engine);
    if let Some(port) = init_listener() {
        engine.write_mirror_port(port);
        // On a Linux host the builder reaches the mirror at the default
        // bridge's gateway (mirror_host): containers have no way to the
        // host's loopback there, so it listens on that address too.
        #[cfg(target_os = "linux")]
        if let Some(gateway) = bridge_gateway(&engine.lock_net()) {
            ensure_bridge_gateway(gateway, port);
        }
    }
}

/// buildkitd.toml lines: this mirror for every registry Asagiri has images
/// from (Docker Hub always), over plain HTTP.
#[cfg(target_os = "linux")]
fn mirror_host(networks: &super::network::Networks) -> String {
    bridge_gateway(networks).map_or_else(|| super::ports::HOST_ADDR.into(), super::network::ip_str)
}

/// The default bridge's gateway, which containers reach the host at.
#[cfg(target_os = "linux")]
fn bridge_gateway(networks: &super::network::Networks) -> Option<[u8; 4]> {
    networks.find("bridge").map(|n| n.gateway).filter(|g| *g != [0; 4])
}

/// A listener on `ip:port` before the address exists: the bridge (and
/// its gateway address) is made with the first container (IP_FREEBIND).
#[cfg(target_os = "linux")]
fn bind_freely(ip: [u8; 4], port: u16) -> io::Result<TcpListener> {
    use std::os::fd::{FromRawFd, OwnedFd};
    // SAFETY: plain socket creation; owned at once.
    let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `fd` is fresh and ours.
    let sock = unsafe { OwnedFd::from_raw_fd(fd) };
    let one: libc::c_int = 1;
    for opt in [(libc::SOL_SOCKET, libc::SO_REUSEADDR), (libc::IPPROTO_IP, libc::IP_FREEBIND)] {
        // SAFETY: setsockopt with an int of the stated size on a socket we own.
        if unsafe { libc::setsockopt(fd, opt.0, opt.1, (&one as *const libc::c_int).cast(), std::mem::size_of::<libc::c_int>() as libc::socklen_t) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    // SAFETY: sockaddr_in is plain data; all-zero is valid, then filled in.
    let mut sin: libc::sockaddr_in = unsafe { std::mem::zeroed() };
    sin.sin_family = libc::AF_INET as libc::sa_family_t;
    sin.sin_port = port.to_be();
    sin.sin_addr.s_addr = u32::from_ne_bytes(ip);
    // SAFETY: bind and listen on our socket with a sockaddr_in of its size.
    unsafe {
        if libc::bind(fd, (&sin as *const libc::sockaddr_in).cast(), std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t) != 0 || libc::listen(fd, 128) != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(TcpListener::from(sock))
}

#[cfg(not(target_os = "linux"))]
fn mirror_host(_networks: &super::network::Networks) -> String {
    super::ports::HOST_ADDR.into()
}

/// Where a build reaches this computer: the address `--add-host
/// x:host-gateway` gets, the one the mirror is reached at. On a Linux host
/// (and Windows' engine in WSL2) that's the default bridge's gateway, as
/// for `docker run`; 198.19.248.254 only leads anywhere in the Mac's VM.
pub fn host_addr(engine: &Engine) -> String {
    mirror_host(&engine.lock_net())
}

/// Adds `mirror` to `registry`'s list, in order, once.
fn add_mirror(registries: &mut Vec<(String, Vec<String>)>, registry: &str, mirror: String) {
    match registries.iter_mut().find(|(r, _)| r == registry) {
        Some((_, mirrors)) => {
            if !mirrors.contains(&mirror) {
                mirrors.push(mirror);
            }
        }
        None => registries.push((registry.to_owned(), vec![mirror])),
    }
}

/// The registries buildkitd.toml has tables for: Docker Hub, and each one
/// an image in the store came from (not this machine's), or came from
/// since the engine started, so removing a registry's last image leaves
/// builds from it as they were.
pub fn registry_names(engine: &Engine) -> Vec<String> {
    let mut names = Vec::new();
    for i in engine.store.images().unwrap_or_default() {
        if let Ok(r) = Reference::parse(&i.name)
            && !names.contains(&r.registry)
            && !asagiri_image::reference::is_local(&r.registry)
        {
            names.push(r.registry);
        }
    }
    remembered(names)
}

/// Registries the store's images have named since the engine started: a
/// few dozen at most, bounded all the same.
static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
const MAX_SEEN: usize = 256;

/// `now` (the store's registries) with those [`SEEN`] before, Docker Hub
/// first; `now` is remembered too.
fn remembered(now: Vec<String>) -> Vec<String> {
    remembered_in(&mut SEEN.lock().unwrap_or_else(|e| e.into_inner()), now)
}

/// [`remembered`] with `seen` as the memory. Every registry in `now` is
/// always in the answer; past [`MAX_SEEN`] the oldest of those no longer
/// in the store are forgotten. Docker Hub is always there, and takes no
/// place in the memory.
fn remembered_in(seen: &mut Vec<String>, now: Vec<String>) -> Vec<String> {
    for r in &now {
        if r != "docker.io" && !seen.contains(r) {
            seen.push(r.clone());
        }
    }
    while seen.len() > MAX_SEEN {
        let Some(i) = seen.iter().position(|r| !now.contains(r)) else { break };
        seen.remove(i);
    }
    let mut names = vec!["docker.io".to_owned()];
    names.extend(seen.iter().cloned());
    names
}

/// The mirror's `host:port` as reached from the builder container (`127.0.0.1`
/// on Linux when the builder uses `--network=host`, else the bridge gateway /
/// VM host address). `None` if the mirror listener for that network mode failed
/// to start.
pub fn upload_endpoint(engine: &Engine, host_net: bool) -> Option<String> {
    let listen = LISTENING.get().copied().flatten()?;
    #[cfg(target_os = "linux")]
    if !host_net {
        let gateway = bridge_gateway(&engine.lock_net())?;
        if !ensure_bridge_gateway(gateway, listen.port) {
            return None;
        }
        return Some(format!("{}:{}", super::network::ip_str(gateway), listen.port));
    }
    let addr = if cfg!(target_os = "linux") && host_net { "127.0.0.1".to_owned() } else { mirror_host(&engine.lock_net()) };
    Some(format!("{addr}:{}", listen.port))
}

/// The builder's `buildkitd.toml` registry tables, with `host_net` selecting
/// `127.0.0.1` on Linux when the builder runs in the host network namespace
/// (`--driver-opt network=host`), where the loopback listener is always up
/// even before `asagiri0` exists.
pub fn config_for(engine: &Engine, configured: &super::registry_config::Config, host_net: bool) -> String {
    // One table per registry: BuildKit refuses a buildkitd.toml that names
    // one twice, and Asagiri's own mirror and Settings' may both cover Hub.
    let mut registries: Vec<(String, Vec<String>)> = Vec::new();
    let mut http: Vec<String> = Vec::new();
    let names = registry_names(engine);
    if let Some(host) = upload_endpoint(engine, host_net) {
        let token = token();
        for name in &names {
            add_mirror(&mut registries, name, format!("{host}/{token}/{name}"));
        }
        http.push(host);
    } else {
        // BuildKit has no network form: a listed network reaches builds
        // through the registries the store names inside it.
        for name in names.into_iter().filter(|n| configured.settings.allows_insecure(n)) {
            registries.push((name, Vec::new()));
        }
    }
    // Settings → Registry mirrors: Docker Hub only, as Docker's are. They
    // come after Asagiri's own mirror, which serves images built or loaded
    // here and answers 404 for everything else.
    for mirror in &configured.mirrors {
        add_mirror(&mut registries, "docker.io", mirror.buildkit());
        if mirror.http && !http.contains(&mirror.host) {
            http.push(mirror.host.clone());
        }
    }
    render_config(registries, http, &configured.settings)
}

/// A TOML basic string. A name or a mirror goes into buildkitd.toml, and one
/// with a quote, a backslash or a control character in it would close or
/// break the string: buildkitd would refuse the whole file, so every build
/// would fail, and the image that carried the name is recorded, so it would
/// keep failing.
fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn render_config(registries: Vec<(String, Vec<String>)>, http: Vec<String>, settings: &asagiri_image::RegistrySettings) -> String {
    let mut entries = std::collections::BTreeMap::<String, (Vec<String>, bool, bool)>::new();
    for (registry, mirrors) in registries {
        for mirror in &mirrors {
            let host = mirror.split('/').next().unwrap_or(mirror);
            if settings.allows_insecure(host) { entries.entry(host.into()).or_default().2 = true; }
        }
        let entry = entries.entry(registry.clone()).or_default();
        entry.0 = mirrors;
        entry.2 = settings.allows_insecure(&registry);
    }
    for host in http { entries.entry(host).or_default().1 = true; }
    for host in settings.authorities() { entries.entry(host.into()).or_default().2 = true; }
    for host in settings.ca_certificates().keys() {
        entries.entry(host.clone()).or_default();
        // Docker references may spell the default HTTPS port explicitly.
        let parsed: ureq::http::uri::Authority = host.parse().expect("validated CA authority");
        if parsed.port().is_none() { entries.entry(format!("{host}:443")).or_default(); }
    }
    let mut out = String::new();
    for (registry, (mirrors, http, insecure)) in entries {
        out.push_str(&format!("[registry.{}]\n", quoted(&registry)));
        if !mirrors.is_empty() {
            let list = mirrors.iter().map(|m| quoted(m)).collect::<Vec<_>>().join(", ");
            out.push_str(&format!("  mirrors = [{list}]\n"));
        }
        // BuildKit's two flags together select HTTPS with a self-signed
        // certificate allowed, then HTTP fallback, for this authority only.
        if http || insecure { out.push_str("  http = true\n"); }
        if insecure { out.push_str("  insecure = true\n"); }
        if let Some(pem) = settings.ca_certificates().get(registry.strip_suffix(":443").unwrap_or(&registry)) {
            out.push_str(&format!("  ca = [{}]\n", serde_json::to_string(&ca_path(pem)).unwrap()));
        }
    }
    out
}

/// A content-addressed filename; no user-controlled authority enters a path.
pub fn ca_path(pem: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest: String = Sha256::digest(pem.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect();
    format!("/etc/buildkit/registry-ca-{digest}.pem")
}

fn serve(listener: TcpListener) {
    serve_until(listener, &AtomicBool::new(false));
}

/// As [`serve`], until `stop` is set (a bridge gateway the bridge left).
fn serve_until(listener: TcpListener, stop: &AtomicBool) {
    for conn in listener.incoming() {
        if stop.load(Ordering::Acquire) {
            return;
        }
        let Ok(conn) = conn else { continue };
        let Some(engine) = CURRENT_ENGINE.lock().unwrap_or_else(|e| e.into_inner()).upgrade() else {
            continue;
        };
        if ACTIVE_WORKERS
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| (n < MAX_MIRROR_WORKERS).then_some(n + 1))
            .is_err()
        {
            continue;
        }
        let guard = WorkerGuard;
        let _ = std::thread::Builder::new().name("asa-build-mirro".into()).spawn(move || {
            let _guard = guard;
            let _ = conn.set_read_timeout(Some(Duration::from_secs(30)));
            let _ = answer(conn, &engine);
        });
    }
}

/// One request, then the connection closes.
fn answer(conn: TcpStream, engine: &Engine) -> io::Result<()> {
    let mut r = BufReader::new((&conn).take(16 << 10));
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or_default().to_owned(), parts.next().unwrap_or_default().to_owned());
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
    }
    let mut w = &conn;
    let head = |w: &mut &TcpStream, status: &str, extra: &str, len: u64| write!(w, "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {len}\r\n{extra}\r\n");
    if method != "GET" && method != "HEAD" {
        return head(&mut w, "405 Method Not Allowed", "", 0);
    }
    match lookup(engine, target.split('?').next().unwrap_or_default(), &token()) {
        Some(Found::Manifest(bytes, media_type, digest)) => {
            head(&mut w, "200 OK", &format!("Content-Type: {media_type}\r\nDocker-Content-Digest: {digest}\r\n"), bytes.len() as u64)?;
            if method == "GET" {
                w.write_all(&bytes)?;
            }
        }
        Some(Found::Blob(path, digest, _pin)) => {
            let mut f = std::fs::File::open(&path)?;
            let len = f.metadata()?.len();
            head(&mut w, "200 OK", &format!("Content-Type: application/octet-stream\r\nDocker-Content-Digest: {digest}\r\n"), len)?;
            if method == "GET" {
                io::copy(&mut f, &mut w)?;
            }
        }
        Some(Found::MemoryBlob(bytes, digest)) => {
            head(&mut w, "200 OK", &format!("Content-Type: application/octet-stream\r\nDocker-Content-Digest: {digest}\r\n"), bytes.len() as u64)?;
            if method == "GET" {
                w.write_all(&bytes)?;
            }
        }
        Some(Found::TempBlob(out, digest)) => {
            let mut f = std::fs::File::open(&out.path)?;
            let len = f.metadata()?.len();
            head(&mut w, "200 OK", &format!("Content-Type: application/octet-stream\r\nDocker-Content-Digest: {digest}\r\n"), len)?;
            if method == "GET" {
                io::copy(&mut f, &mut w)?;
            }
        }
        None => head(&mut w, "404 Not Found", "", 0)?,
    }
    w.flush()
}

const OCI_MANIFEST: &str = "application/vnd.oci.image.manifest.v1+json";
const OCI_INDEX: &str = "application/vnd.oci.image.index.v1+json";
const MAX_MANIFEST: u64 = 4 << 20;

const MAX_MIRROR_REPACKED: usize = 16;

/// Content-Type for raw manifest or index JSON `bytes`.
fn manifest_media_type(bytes: &[u8]) -> String {
    if let Ok(v) = serde_json::from_slice::<Value>(bytes) {
        if let Some(mt) = v["mediaType"].as_str().map(str::trim).filter(|m| !m.is_empty() && !m.contains(['\r', '\n'])) {
            return mt.to_owned();
        }
        if v.get("manifests").is_some() {
            return OCI_INDEX.to_owned();
        }
    }
    OCI_MANIFEST.to_owned()
}

/// Reads a raw upstream manifest or multi-arch index blob saved during `pull`,
/// verifying that its bytes hash to `digest`.
fn stored_manifest(store: &asagiri_image::Store, digest: &str) -> Option<(Vec<u8>, String)> {
    let path = store.blob_path(digest).ok()?;
    let len = std::fs::metadata(&path).ok()?.len();
    if len > MAX_MANIFEST {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    (asagiri_image::store::sha256_digest(&bytes) == digest).then(|| {
        let media_type = manifest_media_type(&bytes);
        (bytes, media_type)
    })
}

#[derive(Debug)]
enum Found {
    Manifest(Vec<u8>, String, String),
    Blob(std::path::PathBuf, String, asagiri_image::store::Pin),
    MemoryBlob(Vec<u8>, String),
    TempBlob(Arc<asagiri_image::compress::Outgoing>, String),
}

struct RepackedImage {
    store_root: std::path::PathBuf,
    registry: String,
    repo: String,
    source_key: (String, Vec<String>),
    manifest_bytes: Vec<u8>,
    manifest_digest: String,
    config_digest: String,
    config_bytes: Option<Vec<u8>>,
    /// `(orig_digest, repacked_digest, temp_gzip_file)` keyed by original layer
    /// digest so multi-layer images and cross-image lookups match cleanly.
    layers: Vec<(String, String, Arc<asagiri_image::compress::Outgoing>)>,
    /// Layer digests that remained on host disk when this cached manifest was built.
    on_disk_layers: Vec<String>,
}

static MIRROR_REPACKED: Mutex<VecDeque<Arc<RepackedImage>>> = Mutex::new(VecDeque::new());

fn repacked_for_image(
    store: &asagiri_image::Store,
    registry: &str,
    repo: &str,
    image: &Image,
    pack: asagiri_image::compress::PackLayerFn<'_>,
) -> Option<Arc<RepackedImage>> {
    let source_key = (
        image.config_digest.clone(),
        image.layers.iter().map(|l| l.digest.clone()).collect::<Vec<_>>(),
    );
    {
        let mut cache = MIRROR_REPACKED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pos) = cache.iter().position(|e| {
            e.store_root == store.root()
                && e.registry == registry
                && e.repo == repo
                && e.source_key == source_key
        }) {
            let valid = cache[pos].layers.iter().all(|(_, _, out)| out.path.is_file())
                && cache[pos]
                    .on_disk_layers
                    .iter()
                    .all(|d| store.verified_blob_path(d).is_ok_and(|p| p.is_file()));
            if valid {
                let entry = cache.remove(pos).expect("index valid");
                cache.push_front(Arc::clone(&entry));
                return Some(entry);
            }
            cache.remove(pos);
        }
    }

    let mut manifest_layers = Vec::with_capacity(image.layers.len());
    let mut replacements: Vec<Option<String>> = Vec::with_capacity(image.layers.len());
    let mut temp_layers: Vec<(String, String, Arc<asagiri_image::compress::Outgoing>)> = Vec::new();
    let mut on_disk_layers: Vec<String> = Vec::new();
    for l in &image.layers {
        let on_disk = store.verified_blob_path(&l.digest).is_ok_and(|p| p.is_file());
        if on_disk {
            manifest_layers.push(json!({"mediaType": l.media_type, "digest": l.digest, "size": l.size}));
            replacements.push(None);
            if !on_disk_layers.contains(&l.digest) {
                on_disk_layers.push(l.digest.clone());
            }
        } else if l.diff_id.is_some() {
            let cached_layer = temp_layers
                .iter()
                .find(|(orig, _, o)| orig == &l.digest && o.path.is_file())
                .map(|(_, _, o)| Arc::clone(o))
                .or_else(|| {
                    let cache = MIRROR_REPACKED.lock().unwrap_or_else(|e| e.into_inner());
                    cache.iter().find_map(|e| {
                        (e.store_root == store.root())
                            .then(|| {
                                e.layers
                                    .iter()
                                    .find(|(orig, _, o)| orig == &l.digest && o.path.is_file())
                                    .map(|(_, _, o)| Arc::clone(o))
                            })
                            .flatten()
                    })
                });
            let out = match cached_layer {
                Some(o) => o,
                None => Arc::new(asagiri_image::compress::outgoing_packed_gzip(store, &l.digest, pack).ok()?),
            };
            manifest_layers.push(json!({
                "mediaType": out.layer.media_type,
                "digest": out.layer.digest,
                "size": out.layer.size,
            }));
            replacements.push(out.layer.diff_id.clone());
            temp_layers.push((l.digest.clone(), out.layer.digest.clone(), out));
        } else {
            return None;
        }
    }

    let orig_cfg = store.read_config(&image.config_digest).ok()?;
    let (config_digest, config_size, config_bytes) = if replacements.iter().any(Option::is_some) {
        match asagiri_image::diffid::rewrite_config_if_changed(&orig_cfg, &replacements).ok()? {
            Some((new_digest, new_bytes)) => {
                let sz = new_bytes.len() as u64;
                (new_digest, sz, Some(new_bytes))
            }
            None => (image.config_digest.clone(), orig_cfg.len() as u64, None),
        }
    } else {
        (image.config_digest.clone(), orig_cfg.len() as u64, None)
    };

    let m = json!({
        "schemaVersion": 2,
        "mediaType": OCI_MANIFEST,
        "config": {"mediaType": "application/vnd.oci.image.config.v1+json", "digest": config_digest, "size": config_size},
        "layers": manifest_layers,
    });
    let manifest_bytes = serde_json::to_vec(&m).ok()?;
    let manifest_digest = asagiri_image::store::sha256_digest(&manifest_bytes);
    let entry = Arc::new(RepackedImage {
        store_root: store.root().to_owned(),
        registry: registry.to_owned(),
        repo: repo.to_owned(),
        source_key,
        manifest_bytes,
        manifest_digest,
        config_digest,
        config_bytes,
        layers: temp_layers,
        on_disk_layers,
    });
    let mut cache = MIRROR_REPACKED.lock().unwrap_or_else(|e| e.into_inner());
    cache.push_front(Arc::clone(&entry));
    while cache.len() > MAX_MIRROR_REPACKED {
        cache.pop_back();
    }
    Some(entry)
}

/// An image's manifest as Asagiri serves it, and its digest.
fn manifest(store: &asagiri_image::Store, i: &Image) -> Option<(Vec<u8>, String)> {
    let config_size = std::fs::metadata(store.blob_path(&i.config_digest).ok()?).ok()?.len();
    let m = json!({
        "schemaVersion": 2,
        "mediaType": OCI_MANIFEST,
        "config": {"mediaType": "application/vnd.oci.image.config.v1+json", "digest": i.config_digest, "size": config_size},
        "layers": i.layers.iter().map(|l| json!({"mediaType": l.media_type, "digest": l.digest, "size": l.size})).collect::<Vec<Value>>(),
    });
    let bytes = serde_json::to_vec(&m).ok()?;
    let digest = asagiri_image::store::sha256_digest(&bytes);
    Some((bytes, digest))
}

/// `/v2/<token>/<registry>/<repo…>/manifests/<tag|digest>` or `…/blobs/<digest>`.
fn parse(path: &str, token: &str) -> Option<(String, String, bool, String)> {
    let rest = path.strip_prefix("/v2/")?.strip_prefix(token)?.strip_prefix('/')?;
    let (registry, rest) = rest.split_once('/')?;
    // The reference is the last segment and the kind the one before it: a
    // repository may itself have a component named `manifests` or `blobs`.
    let (head, reference) = rest.rsplit_once('/')?;
    let (repo, kind) = match head.strip_suffix("/manifests") {
        Some(repo) => (repo, true),
        None => (head.strip_suffix("/blobs")?, false),
    };
    (!repo.is_empty() && !reference.is_empty()).then(|| (registry.to_owned(), repo.to_owned(), kind, reference.to_owned()))
}

/// Local names stay available even when another tag of the same image has
/// a registry digest. Tags pulled or pushed under this exact name go to
/// the registry, which knows all their platforms and their current value.
fn serve_tag(i: &Image) -> bool {
    i.local_tag || i.repo_digest().is_none()
}

fn lookup(engine: &Engine, path: &str, token: &str) -> Option<Found> {
    let pack = |d: &str, out: &mut dyn Write| engine.pack_layer(d, out);
    lookup_with_engine(Some(engine), &engine.store, path, token, Some(&pack))
}

#[cfg_attr(not(test), allow(dead_code))]
fn lookup_with(
    store: &asagiri_image::Store,
    path: &str,
    token: &str,
    pack: Option<asagiri_image::compress::PackLayerFn<'_>>,
) -> Option<Found> {
    lookup_with_engine(None, store, path, token, pack)
}

fn lookup_with_engine(
    engine: Option<&Engine>,
    store: &asagiri_image::Store,
    path: &str,
    token: &str,
    pack: Option<asagiri_image::compress::PackLayerFn<'_>>,
) -> Option<Found> {
    let (registry, repo, is_manifest, reference) = parse(path, token)?;
    let in_repo = |i: &&Image| Reference::parse(&i.name).is_ok_and(|n| n.registry == registry && n.repository == repo);
    let any_evicted = |i: &Image| {
        i.layers
            .iter()
            .any(|l| !store.verified_blob_path(&l.digest).is_ok_and(|p| p.is_file()))
    };
    if is_manifest {
        if reference.starts_with("sha256:") {
            // Pin owned raw manifest/index, repo image blobs (store + guest
            // layers) under the index lock so a concurrent `put_image` or `rmi`
            // cannot delete them before `repacked_for_image` or `manifest` runs.
            let (raw_pin, repo_images, _layer_pin) = store
                .with_images(|images| {
                    let raw_pin = images
                        .iter()
                        .filter(in_repo)
                        .any(|i| (i.digest != i.config_digest && i.digest == reference) || i.index_digest.as_deref() == Some(reference.as_str()))
                        .then(|| store.pin(&reference));
                    let repo_images: Vec<(Image, Vec<asagiri_image::store::Pin>)> = images
                        .iter()
                        .filter(in_repo)
                        .map(|i| {
                            let pins = store.hold_image(i);
                            (i.clone(), pins)
                        })
                        .collect();
                    let layer_pin = engine.map(|e| {
                        let digests: Vec<String> = repo_images
                            .iter()
                            .flat_map(|(i, _)| i.layers.iter().map(|l| l.digest.clone()))
                            .collect();
                        e.pin_layers_owned(&digests)
                    });
                    (raw_pin, repo_images, layer_pin)
                })
                .ok()?;
            // Serve the exact raw manifest or multi-arch index bytes saved
            // during `docker pull` when an image in this repository owns that
            // digest, so digest-pinned builds (`FROM repo:tag@sha256:…` or
            // `FROM repo@sha256:…`) verify cleanly from Asagiri's store (#288, #330).
            if raw_pin.is_some()
                && let Some((b, mt)) = stored_manifest(store, &reference)
            {
                return Some(Found::Manifest(b, mt, reference));
            }
            if let Some((b, d)) = repo_images
                .iter()
                .find_map(|(i, _)| manifest(store, i).filter(|(_, d)| *d == reference))
            {
                return Some(Found::Manifest(b, OCI_MANIFEST.to_owned(), d));
            }
            if let Some(pack_fn) = pack {
                for (i, _) in &repo_images {
                    if serve_tag(i)
                        && any_evicted(i)
                        && let Some(repacked) = repacked_for_image(store, &registry, &repo, i, pack_fn)
                        && repacked.manifest_digest == reference
                    {
                        return Some(Found::Manifest(
                            repacked.manifest_bytes.clone(),
                            OCI_MANIFEST.to_owned(),
                            repacked.manifest_digest.clone(),
                        ));
                    }
                }
            }
            return None;
        }
        let wanted = Reference::parse(&format!("{registry}/{repo}:{reference}")).ok()?.short();
        // A tag a registry published is the registry's to answer: Asagiri holds
        // the one platform it pulled, and serving that says the tag has no
        // other, so a build for another platform takes these binaries and
        // fails on them (issue #57). 404 here makes the builder skip this
        // mirror and pull the platform it asked for.
        let (i, _pins, _layer_pin) = store
            .with_images(|images| {
                let i = images.iter().find(|i| i.name == wanted && serve_tag(i))?.clone();
                let pins = store.hold_image(&i);
                let layer_pin = engine.map(|e| {
                    let digests: Vec<String> = i.layers.iter().map(|l| l.digest.clone()).collect();
                    e.pin_layers_owned(&digests)
                });
                Some((i, pins, layer_pin))
            })
            .ok()??;
        if !any_evicted(&i) {
            let (b, d) = manifest(store, &i)?;
            return Some(Found::Manifest(b, OCI_MANIFEST.to_owned(), d));
        }
        let pack_fn = pack?;
        let repacked = repacked_for_image(store, &registry, &repo, &i, pack_fn)?;
        return Some(Found::Manifest(
            repacked.manifest_bytes.clone(),
            OCI_MANIFEST.to_owned(),
            repacked.manifest_digest.clone(),
        ));
    }
    // Only blobs of that repository's images. Keep the pin inside `Found::Blob`
    // until `answer` finishes opening and streaming the file. Evicted pulled
    // blobs return None (404) so BuildKit falls back to upstream.
    let (repo_images, _pins, _layer_pin) = store
        .with_images(|images| {
            let matching: Vec<Image> = images.iter().filter(in_repo).cloned().collect();
            let mut pins = Vec::new();
            let mut layer_digests = Vec::new();
            for i in &matching {
                pins.extend(store.hold_image(i));
                layer_digests.extend(i.layers.iter().map(|l| l.digest.clone()));
            }
            let layer_pin = engine.map(|e| e.pin_layers_owned(&layer_digests));
            (matching, pins, layer_pin)
        })
        .ok()?;
    if repo_images.iter().any(|i| i.referenced_digests().any(|d| d == reference)) {
        let pin = store.pin(&reference);
        if let Ok(path) = store.verified_blob_path(&reference)
            && path.is_file()
        {
            return Some(Found::Blob(path, reference, pin));
        }
    }
    // Check bounded repacked blobs only when a `serve_tag` local image still
    // exists in `(registry, repo)` and cached on-disk assumptions still hold.
    let cache = MIRROR_REPACKED.lock().unwrap_or_else(|e| e.into_inner());
    for entry in cache.iter() {
        if entry.store_root != store.root() || entry.registry != registry || entry.repo != repo {
            continue;
        }
        let still_owned = repo_images.iter().any(|i| {
            serve_tag(i)
                && entry.source_key.0 == i.config_digest
                && entry.source_key.1.len() == i.layers.len()
                && entry.source_key.1.iter().zip(&i.layers).all(|(a, b)| a == &b.digest)
        });
        let cache_valid = entry
            .on_disk_layers
            .iter()
            .all(|d| store.verified_blob_path(d).is_ok_and(|p| p.is_file()));
        if !still_owned || !cache_valid {
            continue;
        }
        if entry.config_digest == reference
            && let Some(bytes) = &entry.config_bytes
        {
            return Some(Found::MemoryBlob(bytes.clone(), reference));
        }
        if let Some((_, _, out)) = entry.layers.iter().find(|(_, repacked, _)| repacked == &reference)
            && out.path.is_file()
        {
            return Some(Found::TempBlob(Arc::clone(out), reference));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A registry the store named once keeps its builder table after its
    /// last image is removed: the builder is not restarted without it.
    #[test]
    fn a_registry_seen_once_keeps_its_builder_table() {
        let first = remembered(vec!["10.77.0.9:5000".into(), "docker.io".into()]);
        assert_eq!(first[0], "docker.io");
        assert_eq!(first.iter().filter(|r| *r == "docker.io").count(), 1);
        let later = remembered(Vec::new());
        assert!(later.contains(&"10.77.0.9:5000".to_owned()), "{later:?}");
        // A listed network reaches builds through the registries the store
        // names inside it, in one table each.
        let settings = asagiri_image::RegistrySettings::new(&["10.0.0.0/8".into()], 4, 5).unwrap();
        let config = render_config(vec![("10.77.0.9:5000".into(), Vec::new()), ("ghcr.io".into(), Vec::new())], vec![], &settings);
        assert_eq!(config.matches("[registry.\"10.77.0.9:5000\"]").count(), 1);
        assert_eq!(config.matches("insecure = true").count(), 1);
    }

    /// However many registries were seen before, every one the store names
    /// now has its table; the oldest gone from the store make room.
    #[test]
    fn a_full_memory_still_takes_the_stores_registries() {
        let mut seen = Vec::new();
        // One image at a time, each removed before the next is pulled.
        for i in 0..MAX_SEEN + 40 {
            remembered_in(&mut seen, vec![format!("old-{i}.lan:5000")]);
        }
        assert_eq!(seen.len(), MAX_SEEN);
        let names = remembered_in(&mut seen, vec!["docker.io".into(), "new.lan:5000".into()]);
        assert!(names.contains(&"new.lan:5000".to_owned()), "the new registry has its table");
        assert_eq!(names.iter().filter(|n| *n == "docker.io").count(), 1);
        assert!(seen.len() <= MAX_SEEN && !seen.contains(&"docker.io".to_owned()));
        assert!(!seen.contains(&"old-40.lan:5000".to_owned()) && seen.contains(&format!("old-{}.lan:5000", MAX_SEEN + 39)), "the oldest went");
    }

    #[test]
    fn custom_ca_tables_keep_https_verification_and_bind_certificate_bytes() {
        let ca = include_str!("../../../asagiri-image/tests/fixtures/registry-ca/ca.pem");
        let settings = asagiri_image::RegistrySettings::default().with_ca_certificates(&[("registry.example:443".into(), ca.into())].into()).unwrap();
        let config = render_config(vec![], vec![], &settings);
        assert!(config.contains("[registry.\"registry.example\"]"));
        assert!(config.contains("[registry.\"registry.example:443\"]"));
        assert_eq!(config.matches(&ca_path(ca)).count(), 2);
        assert!(!config.contains("insecure"));
        assert!(!config.contains("http ="));
        assert_ne!(ca_path(ca), ca_path(include_str!("../../../asagiri-image/tests/fixtures/registry-ca/other-ca.pem")));
    }

    #[test]
    fn digest_lookup_serves_exact_registry_bytes_only_for_the_owning_repository() {
        let dir = std::env::temp_dir().join(format!("asagiri-mirror-pins-{}", std::process::id()));
        let store = asagiri_image::Store::open(&dir).unwrap();
        let raw = br#"{ "schemaVersion": 2, "manifests": [] }"#;
        let mut writer = store.ingest().unwrap();
        writer.write_all(raw).unwrap();
        let (digest, _) = writer.finish().unwrap();
        store.put_image(Image { name: "app:latest".into(), index_digest: Some(digest.clone()), ..made_here() }).unwrap();
        let request = |repo| lookup_with(&store, &format!("/v2/tok/docker.io/library/{repo}/manifests/{digest}"), "tok", None);
        assert!(matches!(request("app"), Some(Found::Manifest(bytes, media, hash)) if bytes == raw && media == OCI_INDEX && hash == digest));
        assert!(request("other").is_none());
        std::fs::write(store.blob_path(&digest).unwrap(), b"corrupt").unwrap();
        assert!(request("app").is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn parses_mirror_paths() {
        assert_eq!(parse("/v2/tok/docker.io/library/myapp/manifests/dev", "tok"), Some(("docker.io".into(), "library/myapp".into(), true, "dev".into())));
        assert_eq!(parse("/v2/tok/ghcr.io/o/r/blobs/sha256:ab", "tok"), Some(("ghcr.io".into(), "o/r".into(), false, "sha256:ab".into())));
        assert_eq!(parse("/v2/wrong/docker.io/library/a/manifests/x", "tok"), None);
        assert_eq!(parse("/v2/tok/docker.io/manifests/x", "tok"), None);
        assert_eq!(parse("/v2/", "tok"), None);
    }

    /// A repository with a component named `manifests` or `blobs` is a valid
    /// name (Docker's `pathComponent`); its blobs and manifests are found.
    #[test]
    fn a_repository_component_may_be_named_like_a_kind() {
        assert_eq!(
            parse("/v2/tok/docker.io/foo/manifests/bar/blobs/sha256:ab", "tok"),
            Some(("docker.io".into(), "foo/manifests/bar".into(), false, "sha256:ab".into()))
        );
        assert_eq!(
            parse("/v2/tok/docker.io/foo/blobs/bar/manifests/dev", "tok"),
            Some(("docker.io".into(), "foo/blobs/bar".into(), true, "dev".into()))
        );
        assert_eq!(parse("/v2/tok/docker.io/foo/manifests/bar/blobs/", "tok"), None);
        assert_eq!(parse("/v2/tok/docker.io/foo/manifests/a/b", "tok"), None);
    }

    #[test]
    fn mirror_host_matches_the_host_network() {
        let dir = std::env::temp_dir().join(format!("asagiri-mirror-host-{}", std::process::id()));
        let networks = super::super::network::Networks::load(&dir).unwrap();
        #[cfg(target_os = "linux")]
        assert_eq!(mirror_host(&networks), super::super::network::ip_str(networks.find("bridge").unwrap().gateway));
        #[cfg(not(target_os = "linux"))]
        assert_eq!(mirror_host(&networks), super::super::ports::HOST_ADDR);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tag_a_registry_published_is_left_to_it() {
        // Pulled: its digest is its manifest's, so a registry has it.
        let pulled = Image { name: "alpine:3.20".into(), digest: "sha256:manifest".into(), local_tag: false, ..made_here() };
        assert!(!serve_tag(&pulled));
        // Pulled through a configured Docker Hub mirror (#119) or from a multi-arch index.
        let mirrored = Image { mirror: Some("mirror.lan:5000".into()), index_digest: Some("sha256:index".into()), ..pulled.clone() };
        assert!(!serve_tag(&mirrored));
        // Built, loaded or committed here: nothing else can serve it, platform or not.
        assert!(serve_tag(&made_here()));
        // Tagged into another repository (docker tag alpine:3.20 mybase:dev):
        // that name is not in any registry, so the mirror answers for it.
        assert!(serve_tag(&Image { name: "mybase:dev".into(), ..made_here() }));
        assert!(serve_tag(&pulled.tagged("mybase:dev".into())));
    }

    #[test]
    fn a_local_tag_in_the_pulled_repository_is_still_available() {
        let pulled = Image { name: "alpine:3.20".into(), digest: "sha256:manifest".into(), local_tag: false, ..made_here() };
        let local = pulled.tagged("alpine:my-local-base".into());
        assert_eq!(local.repo_digest(), pulled.repo_digest());
        assert!(serve_tag(&local), "repository digests do not mean this local tag was published");
        assert!(!serve_tag(&pulled.tagged(pulled.name.clone())));
    }

    #[test]
    fn old_image_records_do_not_shadow_registry_platforms() {
        let mut stored = serde_json::to_value(made_here()).unwrap();
        stored.as_object_mut().unwrap().remove("local_tag");
        stored["digest"] = json!("sha256:registry-manifest");
        let pulled: Image = serde_json::from_value(stored.clone()).unwrap();
        assert!(!serve_tag(&pulled));
        stored["digest"] = stored["config_digest"].clone();
        let local: Image = serde_json::from_value(stored).unwrap();
        assert!(serve_tag(&local));
    }

    #[test]
    fn lookup_skips_published_tags_but_serves_local_tags_digests_and_blobs() {
        let dir = std::env::temp_dir().join(format!("asagiri-mirror-lookup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = asagiri_image::Store::open(&dir).unwrap();
        let write_blob = |bytes: &[u8]| {
            let mut w = store.ingest().unwrap();
            w.write_all(bytes).unwrap();
            w.finish().unwrap()
        };
        let cfg = json!({"architecture": "amd64", "os": "linux", "config": {}});
        let (cfg_digest, _) = write_blob(&serde_json::to_vec(&cfg).unwrap());
        let (layer_digest, layer_size) = write_blob(b"layer-bytes");
        let layers = vec![asagiri_image::Layer::new(layer_digest.clone(), layer_size, "application/vnd.oci.image.layer.v1.tar+gzip".into())];

        // 1. Registry-pulled image (also when pulled via a #119 mirror): tag
        // lookup returns None (404) so BuildKit falls through to the configured
        // mirror or upstream registry, while digest and blob lookups still hit
        // the local store so cached layers are not re-downloaded.
        let pulled = Image {
            name: "alpine:3.20".into(),
            digest: format!("sha256:{}", "a".repeat(64)),
            index_digest: Some(format!("sha256:{}", "b".repeat(64))),
            mirror: Some("mirror.lan:5000".into()),
            local_tag: false,
            ..asagiri_image::archive::from_config("alpine:3.20".into(), &cfg_digest, &cfg, layers.clone())
        };
        let (_, pulled_manifest_digest) = manifest(&store, &pulled).unwrap();
        store.put_image(pulled.clone()).unwrap();

        assert!(lookup_with(&store, "/v2/tok/docker.io/library/alpine/manifests/3.20", "tok", None).is_none());
        assert!(matches!(
            lookup_with(&store, &format!("/v2/tok/docker.io/library/alpine/manifests/{pulled_manifest_digest}"), "tok", None),
            Some(Found::Manifest(_, _, d)) if d == pulled_manifest_digest
        ));
        assert!(matches!(
            lookup_with(&store, &format!("/v2/tok/docker.io/library/alpine/blobs/{layer_digest}"), "tok", None),
            Some(Found::Blob(_, d, _)) if d == layer_digest
        ));
        assert!(matches!(
            lookup_with(&store, &format!("/v2/tok/docker.io/library/alpine/blobs/{cfg_digest}"), "tok", None),
            Some(Found::Blob(_, d, _)) if d == cfg_digest
        ));
        // Another repository cannot read alpine's blobs.
        assert!(lookup_with(&store, &format!("/v2/tok/docker.io/library/other/blobs/{layer_digest}"), "tok", None).is_none());

        // 2. Retagged into a local repository (`docker tag alpine:3.20 mybase:dev`):
        // served by tag and by blob under the new repository.
        store.put_image(pulled.tagged("mybase:dev".into())).unwrap();
        assert!(matches!(
            lookup_with(&store, "/v2/tok/docker.io/library/mybase/manifests/dev", "tok", None),
            Some(Found::Manifest(_, _, d)) if d == pulled_manifest_digest
        ));
        assert!(matches!(
            lookup_with(&store, &format!("/v2/tok/docker.io/library/mybase/blobs/{layer_digest}"), "tok", None),
            Some(Found::Blob(_, d, _)) if d == layer_digest
        ));

        // 3. Built, loaded or committed here: served by tag until pushed to a registry.
        let local = asagiri_image::archive::from_config("localhost:5000/myapp:dev".into(), &cfg_digest, &cfg, layers.clone());
        store.put_image(local).unwrap();
        assert!(matches!(lookup_with(&store, "/v2/tok/localhost:5000/myapp/manifests/dev", "tok", None), Some(Found::Manifest(..))));
        store.set_pushed("localhost:5000/myapp:dev", &cfg_digest, &format!("sha256:{}", "c".repeat(64))).unwrap();
        assert!(lookup_with(&store, "/v2/tok/localhost:5000/myapp/manifests/dev", "tok", None).is_none());

        // 4. Digest-pinned multi-arch pull (`docker pull oven/bun:1-alpine@sha256:<index>`):
        // raw index and platform manifest bytes are served verbatim with their
        // upstream Content-Type so BuildKit's SHA-256 verification succeeds (#288, #330).
        let raw_manifest = format!(
            "{{\n  \"schemaVersion\": 2,\n  \"mediaType\": \"application/vnd.docker.distribution.manifest.v2+json\",\n  \"config\": {{\"mediaType\": \"application/vnd.docker.container.image.v1+json\", \"size\": 42, \"digest\": \"{cfg_digest}\"}},\n  \"layers\": [{{\"mediaType\": \"application/vnd.docker.image.rootfs.diff.tar.gzip\", \"size\": {layer_size}, \"digest\": \"{layer_digest}\"}}]\n}}"
        );
        let (raw_man_digest, _) = write_blob(raw_manifest.as_bytes());
        let raw_index = format!(
            "{{\n  \"schemaVersion\": 2,\n  \"mediaType\": \"application/vnd.oci.image.index.v1+json\",\n  \"manifests\": [\n    {{\"mediaType\": \"application/vnd.docker.distribution.manifest.v2+json\", \"size\": {}, \"digest\": \"{raw_man_digest}\", \"platform\": {{\"architecture\": \"amd64\", \"os\": \"linux\"}}}},\n    {{\"mediaType\": \"application/vnd.docker.distribution.manifest.v2+json\", \"size\": 999, \"digest\": \"sha256:{}\", \"platform\": {{\"architecture\": \"arm64\", \"os\": \"linux\"}}}}\n  ]\n}}",
            raw_manifest.len(),
            "e".repeat(64)
        );
        let (raw_idx_digest, _) = write_blob(raw_index.as_bytes());
        let pinned = Image {
            name: format!("oven/bun@{raw_idx_digest}"),
            digest: raw_man_digest.clone(),
            index_digest: Some(raw_idx_digest.clone()),
            ..asagiri_image::archive::from_config(format!("oven/bun@{raw_idx_digest}"), &cfg_digest, &cfg, layers)
        };
        store.put_image(pinned).unwrap();
        match lookup_with(&store, &format!("/v2/tok/docker.io/oven/bun/manifests/{raw_idx_digest}"), "tok", None) {
            Some(Found::Manifest(b, mt, d)) => {
                assert_eq!(b, raw_index.as_bytes(), "exact upstream index bytes");
                assert_eq!(asagiri_image::store::sha256_digest(&b), raw_idx_digest);
                assert_eq!(mt, "application/vnd.oci.image.index.v1+json");
                assert_eq!(d, raw_idx_digest);
            }
            other => panic!("expected raw index manifest, got {other:?}"),
        }
        match lookup_with(&store, &format!("/v2/tok/docker.io/oven/bun/manifests/{raw_man_digest}"), "tok", None) {
            Some(Found::Manifest(b, mt, d)) => {
                assert_eq!(b, raw_manifest.as_bytes(), "exact upstream platform manifest bytes");
                assert_eq!(asagiri_image::store::sha256_digest(&b), raw_man_digest);
                assert_eq!(mt, "application/vnd.docker.distribution.manifest.v2+json");
                assert_eq!(d, raw_man_digest);
            }
            other => panic!("expected raw platform manifest, got {other:?}"),
        }
        // Unpulled platform digest returns None (404) so BuildKit falls back to the registry.
        assert!(lookup_with(&store, &format!("/v2/tok/docker.io/oven/bun/manifests/sha256:{}", "e".repeat(64)), "tok", None).is_none());
        // Cross-repo isolation holds for raw manifests too.
        assert!(lookup_with(&store, &format!("/v2/tok/docker.io/library/other/manifests/{raw_idx_digest}"), "tok", None).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An image built here: no registry has it.
    fn made_here() -> Image {
        let config_digest = "sha256:config".to_owned();
        Image {
            name: "myapp:dev".into(),
            digest: config_digest.clone(),
            index_digest: None,
            local_tag: true,
            config_digest,
            layers: Vec::new(),
            size: 0,
            platform: "linux/amd64".into(),
            created: String::new(),
            pulled_at: 0,
            config: asagiri_image::RunConfig::default(),
            mirror: None,
        }
    }

    #[test]
    fn token_file_is_private_from_the_start() {
        use std::os::unix::fs::PermissionsExt;
        let p = std::env::temp_dir().join(format!("asagiri-mirror-token-{}", std::process::id()));
        // A leftover readable by everyone is replaced, not reused with its mode.
        std::fs::write(&p, "old").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        save_token(&p, "0123456789abcdef0123456789abcdef").unwrap();
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "0123456789abcdef0123456789abcdef");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn registry_transport_settings_share_one_table_with_mirrors() {
        let settings = asagiri_image::RegistrySettings::new(&["registry.example:5000".into(), "docker.io".into()], 4, 5).unwrap();
        let config = render_config(vec![("docker.io".into(), vec!["registry.example:5000/cache".into()])],
            vec!["127.0.0.1:1234".into()], &settings);
        assert_eq!(config.matches("[registry.\"docker.io\"]").count(), 1);
        assert_eq!(config.matches("[registry.\"registry.example:5000\"]").count(), 1);
        assert!(config.contains("mirrors = [\"registry.example:5000/cache\"]"));
        assert_eq!(config.matches("insecure = true").count(), 2);
        assert_eq!(config.matches("http = true").count(), 3);
        assert!(!config.contains("registry.example:5001"));
    }

    /// A registry name from an image reaches buildkitd.toml. A quote, a
    /// backslash or a newline in it must not close the string or inject a
    /// table: buildkitd refuses the whole file, and every build fails until
    /// the image is removed (#746).
    #[test]
    fn names_are_quoted_for_toml() {
        assert_eq!(super::quoted("registry.corp"), "\"registry.corp\"");
        assert_eq!(super::quoted("evil\".com"), "\"evil\\\".com\"");
        assert_eq!(super::quoted("a\\b"), "\"a\\\\b\"");
        assert_eq!(super::quoted("a\nb\rc\td"), "\"a\\nb\\rc\\td\"");
        assert_eq!(super::quoted("a\u{7}b\u{7f}c"), "\"a\\u0007b\\u007Fc\"");
        let mut registries = Vec::new();
        add_mirror(&mut registries, "evil\"].com\n[worker.oci]", "127.0.0.1:47391/tok/evil\"].com\n[worker.oci]".into());
        let toml = super::render_config(registries, vec![], &asagiri_image::RegistrySettings::default());
        assert!(
            toml.contains("[registry.\"evil\\\"].com\\n[worker.oci]\"]\n  mirrors = [\"127.0.0.1:47391/tok/evil\\\"].com\\n[worker.oci]\"]\n"),
            "{toml}"
        );
        assert!(!toml.lines().any(|l| l.starts_with("[worker")), "{toml}");
        // A name that could have carried one is not a reference any more.
        for bad in ["evil\".com/x:1", "evil\\com/x:1", "host/x:ta\"g", "host/x?y:1", "h#x/y:1"] {
            assert!(asagiri_image::Reference::parse(bad).is_err(), "{bad:?}");
        }
    }

    /// Held by the tests that move the bridge gateway the mirror listens on.
    static BRIDGE_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn upload_endpoint_follows_settled_bridge_gateway_and_serves_current_engine() {
        let _serial = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let p = init_listener().expect("loopback mirror listener");
        assert_eq!(port(), Some(p));

        for step in 0..2 {
            let dir = std::env::temp_dir().join(format!("asagiri-mirror-rebind-{}-{step}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let store = asagiri_image::Store::open(&dir).unwrap();
            let engine = Engine::boot(store).unwrap();
            start(&engine);

            let mut conn = TcpStream::connect(("127.0.0.1", p)).unwrap();
            conn.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            conn.write_all(b"GET /v2/ HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").unwrap();
            let mut resp = String::new();
            conn.read_to_string(&mut resp).unwrap();
            // Asagiri's mirror has no `/v2/` ping (one GET/HEAD per connection
            // for mirror paths only): any answer at all shows the listener
            // reached this engine; a dropped one would leave `resp` empty.
            assert!(resp.starts_with("HTTP/1.1 404 Not Found"), "step {step}: {resp}");

            let host_ep = upload_endpoint(&engine, true).expect("host-net upload endpoint");
            if cfg!(target_os = "linux") {
                assert_eq!(host_ep, format!("127.0.0.1:{p}"));
            } else {
                assert_eq!(host_ep, format!("{}:{p}", super::super::ports::HOST_ADDR));
            }

            #[cfg(target_os = "linux")]
            {
                let initial_gw = bridge_gateway(&engine.lock_net()).expect("initial bridge gateway");
                let ep1 = upload_endpoint(&engine, false).expect("initial bridge endpoint");
                assert_eq!(ep1, format!("{}:{p}", super::super::network::ip_str(initial_gw)));
                let settled_gw = if initial_gw == [172, 29, 0, 1] { [172, 30, 0, 1] } else { [172, 29, 0, 1] };
                if let Some(net) = engine.lock_net().find_mut("bridge") {
                    net.gateway = settled_gw;
                }
                let ep2 = upload_endpoint(&engine, false).expect("settled bridge endpoint");
                assert_eq!(ep2, format!("{}:{p}", super::super::network::ip_str(settled_gw)));
            }

            drop(engine);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// The IPv4 addresses other than 127.0.0.1 that a socket of this
    /// network namespace listens on at `port` (`/proc/net/tcp`, state 0A).
    #[cfg(target_os = "linux")]
    fn non_loopback_listeners(port: u16) -> Vec<[u8; 4]> {
        let table = std::fs::read_to_string("/proc/net/tcp").unwrap();
        let mut found: Vec<[u8; 4]> = table.lines().skip(1).filter_map(|line| {
            let mut cols = line.split_whitespace();
            let local = cols.nth(1)?;
            let state = cols.nth(1)?;
            let (ip, at) = local.split_once(':')?;
            // The kernel prints the address as a u32 in host byte order.
            let ip = u32::from_str_radix(ip, 16).ok()?.to_ne_bytes();
            (state == "0A" && u16::from_str_radix(at, 16).ok()? == port && ip != [127, 0, 0, 1]).then_some(ip)
        }).collect();
        found.sort();
        found
    }

    /// How many IPv6 sockets of this network namespace listen on `port`.
    #[cfg(target_os = "linux")]
    fn ipv6_listeners(port: u16) -> usize {
        let Ok(table) = std::fs::read_to_string("/proc/net/tcp6") else { return 0 };
        table.lines().skip(1).filter(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            cols.len() > 3 && cols[3] == "0A" && cols[1].rsplit_once(':').and_then(|(_, at)| u16::from_str_radix(at, 16).ok()) == Some(port)
        }).count()
    }

    /// Lead s3a item b: once the bridge moves to another subnet, the mirror
    /// listens on that gateway alone; the old one is closed, and loopback
    /// aside nothing else listens on the mirror's port.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_mirror_listens_only_on_the_current_bridge_gateway() {
        let _serial = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let p = init_listener().expect("loopback mirror listener");
        let dir = std::env::temp_dir().join(format!("asagiri-mirror-one-gateway-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let engine = Engine::boot(asagiri_image::Store::open(&dir).unwrap()).unwrap();
        start(&engine);
        let initial = bridge_gateway(&engine.lock_net()).expect("initial bridge gateway");
        let other = if initial == [172, 29, 0, 1] { [172, 30, 0, 1] } else { [172, 29, 0, 1] };
        for gateway in [initial, other, initial] {
            if let Some(net) = engine.lock_net().find_mut("bridge") {
                net.gateway = gateway;
            }
            let at = upload_endpoint(&engine, false).expect("bridge endpoint");
            assert_eq!(at, format!("{}:{p}", super::super::network::ip_str(gateway)));
            // The old listener's thread closes its socket after shutdown wakes it.
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let mut seen = non_loopback_listeners(p);
            while seen != [gateway] && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
                seen = non_loopback_listeners(p);
            }
            assert_eq!(seen, vec![gateway], "listeners on port {p} with the bridge gateway at {gateway:?}");
            assert_eq!(ipv6_listeners(p), 0, "no IPv6 listener on the mirror's port {p}");
            assert_eq!(BRIDGE_LISTENERS.lock().unwrap().iter().map(|b| b.gateway).collect::<Vec<_>>(), vec![gateway]);
        }
        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lookup_returns_404_for_evicted_pulled_blobs_and_repacks_local_images() {
        let dir = std::env::temp_dir().join(format!("asagiri-mirror-evicted-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = asagiri_image::Store::open(&dir).unwrap();
        let write_blob = |bytes: &[u8]| {
            let mut w = store.ingest().unwrap();
            w.write_all(bytes).unwrap();
            w.finish().unwrap()
        };

        let orig_tar = b"original tar payload padded".to_vec();
        let orig_diff = asagiri_image::store::sha256_digest(&orig_tar);
        let cfg = json!({"architecture": "amd64", "os": "linux", "config": {}, "rootfs": {"type": "layers", "diff_ids": [&orig_diff]}});
        let (cfg_digest, _) = write_blob(&serde_json::to_vec(&cfg).unwrap());
        let (pulled_d, pulled_sz) = write_blob(b"compressed-pulled");
        let (local_d, local_sz) = write_blob(b"compressed-local");

        let mut pulled_layer = asagiri_image::Layer::new(
            pulled_d.clone(),
            pulled_sz,
            "application/vnd.oci.image.layer.v1.tar+gzip".into(),
        );
        pulled_layer.diff_id = Some(orig_diff.clone());
        pulled_layer.unpacked_bytes = Some(orig_tar.len() as u64);
        let pulled = Image {
            name: "alpine:3.20".into(),
            digest: format!("sha256:{}", "a".repeat(64)),
            local_tag: false,
            ..asagiri_image::archive::from_config("alpine:3.20".into(), &cfg_digest, &cfg, vec![pulled_layer])
        };
        store.put_image(pulled).unwrap();
        assert!(store.evict_unpacked_blob(&pulled_d) >= pulled_sz);

        let mut local_layer = asagiri_image::Layer::new(
            local_d.clone(),
            local_sz,
            "application/vnd.oci.image.layer.v1.tar".into(),
        );
        local_layer.diff_id = Some(orig_diff);
        local_layer.unpacked_bytes = Some(orig_tar.len() as u64);
        // Only a layer a registry can give back is evicted (Kiri issue 1478):
        // this one stands for one whose registry no longer answers.
        local_layer.source = Some("registry.invalid/myapp".into());
        let local = asagiri_image::archive::from_config("localhost:5000/myapp:evicted".into(), &cfg_digest, &cfg, vec![local_layer]);
        store.put_image(local).unwrap();
        assert!(store.evict_unpacked_blob(&local_d) >= local_sz);

        let repacked_tar = b"repacked guest tar bytes".to_vec();
        let repacked_diff = asagiri_image::store::sha256_digest(&repacked_tar);
        let pack = |digest: &str, out: &mut dyn Write| -> io::Result<u64> {
            assert_eq!(digest, local_d);
            out.write_all(&repacked_tar)?;
            Ok(repacked_tar.len() as u64)
        };

        // Evicted pulled blob must return None (404) so BuildKit falls back upstream.
        assert!(
            lookup_with(&store, &format!("/v2/tok/docker.io/library/alpine/blobs/{pulled_d}"), "tok", Some(&pack)).is_none(),
            "evicted pulled blob must return 404"
        );

        // Local-only (`serve_tag`) image with evicted layer serves repacked manifest,
        // rewritten config JSON (`MemoryBlob`), and repacked gzip layer (`TempBlob`).
        let man_bytes = match lookup_with(&store, "/v2/tok/localhost:5000/myapp/manifests/evicted", "tok", Some(&pack)) {
            Some(Found::Manifest(b, mt, _)) => {
                assert_eq!(mt, OCI_MANIFEST);
                b
            }
            other => panic!("expected repacked manifest, got {other:?}"),
        };
        let man: Value = serde_json::from_slice(&man_bytes).unwrap();
        let repacked_cfg_digest = man["config"]["digest"].as_str().unwrap();
        let repacked_layer_digest = man["layers"][0]["digest"].as_str().unwrap();
        assert_ne!(repacked_cfg_digest, cfg_digest);

        match lookup_with(&store, &format!("/v2/tok/localhost:5000/myapp/blobs/{repacked_cfg_digest}"), "tok", Some(&pack)) {
            Some(Found::MemoryBlob(bytes, d)) => {
                assert_eq!(d, repacked_cfg_digest);
                let parsed: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(parsed["rootfs"]["diff_ids"], json!([repacked_diff]));
            }
            other => panic!("expected rewritten config MemoryBlob, got {other:?}"),
        }
        match lookup_with(&store, &format!("/v2/tok/localhost:5000/myapp/blobs/{repacked_layer_digest}"), "tok", Some(&pack)) {
            Some(Found::TempBlob(out, d)) => {
                assert_eq!(d, repacked_layer_digest);
                assert!(out.path.is_file());
                let mut back = Vec::new();
                flate2::read::MultiGzDecoder::new(std::fs::File::open(&out.path).unwrap())
                    .read_to_end(&mut back)
                    .unwrap();
                assert_eq!(back, repacked_tar);
            }
            other => panic!("expected repacked layer TempBlob, got {other:?}"),
        }
        // Cross-repo isolation holds for repacked blobs too.
        assert!(
            lookup_with(&store, &format!("/v2/tok/docker.io/library/other/blobs/{repacked_layer_digest}"), "tok", Some(&pack))
                .is_none()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lookup_repacks_multi_layer_evicted_and_invalidates_on_disk_eviction_with_engine_pin() {
        use std::io::Read as _;
        use std::io::Write as _;

        let dir = std::env::temp_dir().join(format!("asagiri-mirror-multi-evicted-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let engine = super::super::engine::boot_without_vm(&dir);
        let write_blob = |bytes: &[u8]| -> (String, u64) {
            let mut w = engine.store.ingest().unwrap();
            w.write_all(bytes).unwrap();
            w.finish().unwrap()
        };

        let tar1 = b"layer-one-content".to_vec();
        let tar2 = b"layer-two-content-different".to_vec();
        let diff1 = asagiri_image::store::sha256_digest(&tar1);
        let diff2 = asagiri_image::store::sha256_digest(&tar2);
        let cfg = json!({"architecture": "amd64", "os": "linux", "config": {}, "rootfs": {"type": "layers", "diff_ids": [&diff1, &diff2]}});
        let (cfg_digest, _) = write_blob(&serde_json::to_vec(&cfg).unwrap());
        let (d1, sz1) = write_blob(b"gz-layer-1");
        let (d2, sz2) = write_blob(b"gz-layer-2");

        let mut l1 = asagiri_image::Layer::new(d1.clone(), sz1, "application/vnd.oci.image.layer.v1.tar+gzip".into());
        l1.diff_id = Some(diff1.clone());
        l1.unpacked_bytes = Some(tar1.len() as u64);
        let mut l2 = asagiri_image::Layer::new(d2.clone(), sz2, "application/vnd.oci.image.layer.v1.tar+gzip".into());
        l2.diff_id = Some(diff2.clone());
        l2.unpacked_bytes = Some(tar2.len() as u64);
        // Only a layer a registry can give back is evicted (Kiri issue 1478):
        // these stand for ones whose registry no longer answers.
        l1.source = Some("registry.invalid/multi".into());
        l2.source = Some("registry.invalid/multi".into());
        let img = asagiri_image::archive::from_config("localhost:5000/multi:v1".into(), &cfg_digest, &cfg, vec![l1, l2]);
        engine.store.put_image(img).unwrap();

        // Start with layer 1 still on disk and only layer 2 evicted, so cache
        // entry records `on_disk_layers = [d1]`.
        assert!(engine.store.evict_unpacked_blob(&d2) >= sz2);

        let retained_saw_both = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let retained_flag = std::sync::Arc::clone(&retained_saw_both);
        let d1_check = d1.clone();
        let d2_check = d2.clone();
        let tar1_c = tar1.clone();
        let tar2_c = tar2.clone();
        let eng_weak = std::sync::Arc::downgrade(&engine);
        engine
            .pack_layer_fixture
            .set(Box::new(move |digest, out| {
                if let Some(eng) = eng_weak.upgrade()
                    && let Some(kept) = eng.retained_layers()
                    && kept.contains(&d1_check)
                    && kept.contains(&d2_check)
                {
                    retained_flag.store(true, std::sync::atomic::Ordering::SeqCst);
                }
                if digest == d1_check {
                    out.write_all(&tar1_c)?;
                    Ok(tar1_c.len() as u64)
                } else if digest == d2_check {
                    out.write_all(&tar2_c)?;
                    Ok(tar2_c.len() as u64)
                } else {
                    Err(io::Error::new(io::ErrorKind::NotFound, digest))
                }
            }))
            .ok()
            .unwrap();

        // Request 1: layer 1 on disk, layer 2 repacked.
        let man1_bytes = match lookup(&engine, "/v2/tok/localhost:5000/multi/manifests/v1", "tok") {
            Some(Found::Manifest(b, _, _)) => b,
            other => panic!("expected manifest 1, got {other:?}"),
        };
        assert!(retained_saw_both.load(std::sync::atomic::Ordering::SeqCst), "lookup must hold Engine::pin_layers across pack_layer");
        let man1: Value = serde_json::from_slice(&man1_bytes).unwrap();
        assert_eq!(man1["layers"][0]["digest"].as_str(), Some(d1.as_str()));
        let repacked_d2_first = man1["layers"][1]["digest"].as_str().unwrap().to_owned();

        // Now evict layer 1 from host disk too! Cache entry must invalidate
        // because `d1` in `on_disk_layers` is absent, and repack BOTH layers
        // with distinct digests and distinct decompressed payloads.
        assert!(engine.store.evict_unpacked_blob(&d1) >= sz1);
        let man2_bytes = match lookup(&engine, "/v2/tok/localhost:5000/multi/manifests/v1", "tok") {
            Some(Found::Manifest(b, _, _)) => b,
            other => panic!("expected invalidated+repacked manifest 2, got {other:?}"),
        };
        let man2: Value = serde_json::from_slice(&man2_bytes).unwrap();
        let repacked_d1 = man2["layers"][0]["digest"].as_str().unwrap();
        let repacked_d2 = man2["layers"][1]["digest"].as_str().unwrap();
        assert_ne!(repacked_d1, d1);
        assert_eq!(repacked_d2, repacked_d2_first, "cross-cache reuses repacked layer 2 by original digest");
        assert_ne!(repacked_d1, repacked_d2, "layer 1 and layer 2 must produce distinct repacked digests");

        let read_gz_blob = |blob_d: &str| -> Vec<u8> {
            match lookup(&engine, &format!("/v2/tok/localhost:5000/multi/blobs/{blob_d}"), "tok") {
                Some(Found::TempBlob(out, got_d)) => {
                    assert_eq!(got_d, blob_d);
                    let mut back = Vec::new();
                    flate2::read::MultiGzDecoder::new(std::fs::File::open(&out.path).unwrap())
                        .read_to_end(&mut back)
                        .unwrap();
                    back
                }
                other => panic!("expected TempBlob for {blob_d}, got {other:?}"),
            }
        };
        assert_eq!(read_gz_blob(repacked_d1), tar1);
        assert_eq!(read_gz_blob(repacked_d2), tar2);

        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
