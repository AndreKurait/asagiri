//! Pulls images from and pushes them to OCI and Docker registries, with
//! the credentials `docker login` stored (the CLI sends them along).

use std::collections::HashMap;
use std::fmt;
use std::io::{self, Read, Write};
use std::sync::Mutex;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Deserialize;

use crate::cancel::Cancel;
use crate::mirror::Mirror;
use crate::tags::{next_link, version_order};
use crate::reference::Reference;
use crate::RegistrySettings;
use crate::store::{Image, Layer, Pin, RunConfig, Store, sha256_digest};

const ACCEPT: &str = "application/vnd.oci.image.index.v1+json, \
    application/vnd.docker.distribution.manifest.list.v2+json, \
    application/vnd.oci.image.manifest.v1+json, \
    application/vnd.docker.distribution.manifest.v2+json";

#[derive(Debug)]
pub enum Error {
    Http(String),
    Status { url: String, status: u16, body: String },
    NoPlatform { wanted: String, available: Vec<String> },
    Manifest(String),
    /// No such image or tag, in the words `docker pull` uses.
    NotFound(String),
    Io(io::Error),
    /// Stopped by its [`Cancel`]; nothing was recorded.
    Cancelled,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Http(e) => write!(f, "network error: {e}"),
            Error::Status { url, status, body } => {
                write!(f, "{url} returned HTTP {status}")?;
                if !body.is_empty() {
                    write!(f, ": {}", body.chars().take(200).collect::<String>())?;
                }
                Ok(())
            }
            Error::NoPlatform { wanted, available } => {
                write!(f, "no {wanted} image; available: {}", available.join(", "))
            }
            Error::Manifest(e) => write!(f, "unexpected manifest: {e}"),
            Error::NotFound(e) => write!(f, "{e}"),
            Error::Io(e) => write!(f, "{e}"),
            Error::Cancelled => write!(f, "pull cancelled"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<crate::diffid::Error> for Error {
    fn from(e: crate::diffid::Error) -> Self {
        match e {
            crate::diffid::Error::Cancelled => Error::Cancelled,
            e => Error::Io(e.into()),
        }
    }
}

impl From<ureq::Error> for Error {
    fn from(e: ureq::Error) -> Self {
        Error::Http(e.to_string())
    }
}

/// The platform to pull, e.g. `linux/arm64`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Platform {
    pub os: String,
    pub architecture: String,
    pub variant: Option<String>,
}

impl Platform {
    /// `linux/amd64`, `linux/arm64/v8`, `amd64`: the CLI's `--platform`.
    pub fn parse(s: &str) -> Option<Platform> {
        let mut parts = s.split('/');
        let first = parts.next()?;
        let (os, arch) = match parts.next() {
            Some(arch) => (first, arch),
            None => ("linux", first),
        };
        let arch = match arch {
            "x86_64" | "x86-64" => "amd64",
            "aarch64" => "arm64",
            a => a,
        };
        let variant = parts.next();
        if os.is_empty() || arch.is_empty() || variant == Some("") || parts.next().is_some() {
            return None;
        }
        Some(Platform { os: os.to_owned(), architecture: arch.to_owned(), variant: variant.map(str::to_owned) })
    }

    /// Linux on this machine's CPU architecture, which is what the guest runs.
    pub fn host_linux() -> Platform {
        let architecture = match std::env::consts::ARCH {
            "aarch64" => "arm64",
            "x86_64" => "amd64",
            other => other,
        };
        Platform { os: "linux".into(), architecture: architecture.into(), variant: None }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.os, self.architecture)
    }
}

#[derive(Debug, Clone)]
pub enum PushProgress {
    Exists { digest: String },
    Uploading { digest: String, size: u64 },
    Pushed { digest: String },
}

const OCI_MANIFEST: &str = "application/vnd.oci.image.manifest.v1+json";

/// Docker layer media types, spelled the OCI way for an OCI manifest.
fn oci_layer_type(media_type: &str) -> &str {
    match media_type {
        "application/vnd.docker.image.rootfs.diff.tar.gzip" => "application/vnd.oci.image.layer.v1.tar+gzip",
        "application/vnd.docker.image.rootfs.diff.tar" => "application/vnd.oci.image.layer.v1.tar",
        other => other,
    }
}

/// The response if it is a success, else its status and body as an error.
fn ok(mut resp: ureq::http::Response<ureq::Body>, url: &str) -> Result<ureq::http::Response<ureq::Body>, Error> {
    let status = resp.status().as_u16();
    if (200..300).contains(&status) {
        return Ok(resp);
    }
    let body = resp.body_mut().with_config().limit(64 << 10).read_to_string().unwrap_or_default();
    Err(Error::Status { url: url.to_owned(), status, body })
}

#[derive(Debug, Clone)]
pub enum Progress {
    Resolved { layers: usize, bytes: u64, cached: usize },
    /// Each layer, once the manifest is read and before any downloads.
    Layer { digest: String, size: u64, cached: bool },
    /// Bytes of a layer so far, every half MB or so.
    Downloading { digest: String, got: u64, size: u64 },
    LayerDone { digest: String, bytes: u64, cached: bool },
    /// A mirror that did not have the image (or did not answer): the pull
    /// tries the next mirror, then Docker Hub itself. `reason` is the
    /// mirror's answer made printable: no control characters, 200 at most.
    MirrorFallback { mirror: String, reason: String },
    /// The image came from this mirror rather than from Docker Hub itself
    /// (the image records it too, [`Image::mirror`]).
    FromMirror { mirror: String },
}

/// What `docker login` saved, as the CLI sends it in `X-Registry-Auth`
/// (base64url JSON) and in `POST /auth`.
#[derive(Debug, Clone, Default)]
pub struct Credentials {
    pub username: String,
    pub password: String,
    /// `base64(user:password)`, which some clients send instead.
    pub auth: String,
    pub server_address: String,
    /// An OAuth refresh token from an earlier login.
    pub identity_token: String,
    /// A bearer token to use as is.
    pub registry_token: String,
}

/// Reads the way Docker reads an AuthConfig: keys match in any case, a JSON
/// null leaves a field as it was (docker-java sends every field, the unused
/// ones as null, Kiri-654), and a top-level null is an empty config.
impl<'de> Deserialize<'de> for Credentials {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(CredentialsVisitor { loose: false })
    }
}

/// One entry of the CLI's `X-Registry-Config`, read the way Docker reads it:
/// an entry that is not an object is empty, and a field of the wrong type is
/// skipped, leaving the rest of the entry and the other entries as they are.
#[derive(Debug, Clone, Default)]
pub struct LooseCredentials(pub Credentials);

impl<'de> Deserialize<'de> for LooseCredentials {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(CredentialsVisitor { loose: true }).map(LooseCredentials)
    }
}

/// An AuthConfig key, matched in any ASCII case without copying it.
#[derive(Clone, Copy)]
enum Field {
    Username,
    Password,
    Auth,
    ServerAddress,
    IdentityToken,
    RegistryToken,
    Other,
}

impl<'de> Deserialize<'de> for Field {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = Field;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a field name")
            }
            fn visit_str<E>(self, key: &str) -> Result<Field, E> {
                const NAMES: [(&str, Field); 6] = [
                    ("username", Field::Username),
                    ("password", Field::Password),
                    ("auth", Field::Auth),
                    ("serveraddress", Field::ServerAddress),
                    ("identitytoken", Field::IdentityToken),
                    ("registrytoken", Field::RegistryToken),
                ];
                Ok(NAMES.into_iter().find(|(n, _)| n.eq_ignore_ascii_case(key)).map_or(Field::Other, |(_, f)| f))
            }
        }
        d.deserialize_identifier(V)
    }
}

/// A field's value when loose: a string is the value, anything else
/// (null, a number, a bool, an array, an object) leaves the field as it was.
struct Loose(Option<String>);

impl<'de> Deserialize<'de> for Loose {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Loose;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("any value")
            }
            fn visit_str<E>(self, v: &str) -> Result<Loose, E> {
                Ok(Loose(Some(v.to_owned())))
            }
            fn visit_string<E>(self, v: String) -> Result<Loose, E> {
                Ok(Loose(Some(v)))
            }
            fn visit_unit<E>(self) -> Result<Loose, E> {
                Ok(Loose(None))
            }
            fn visit_bool<E>(self, _: bool) -> Result<Loose, E> {
                Ok(Loose(None))
            }
            fn visit_i64<E>(self, _: i64) -> Result<Loose, E> {
                Ok(Loose(None))
            }
            fn visit_u64<E>(self, _: u64) -> Result<Loose, E> {
                Ok(Loose(None))
            }
            fn visit_f64<E>(self, _: f64) -> Result<Loose, E> {
                Ok(Loose(None))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut s: A) -> Result<Loose, A::Error> {
                while s.next_element::<serde::de::IgnoredAny>()?.is_some() {}
                Ok(Loose(None))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut m: A) -> Result<Loose, A::Error> {
                while m.next_entry::<serde::de::IgnoredAny, serde::de::IgnoredAny>()?.is_some() {}
                Ok(Loose(None))
            }
        }
        d.deserialize_any(V)
    }
}

/// Reads an AuthConfig object. Strict, as for `X-Registry-Auth` and
/// `POST /auth`: a value that is neither a string nor null is an error.
/// Loose, as for an `X-Registry-Config` entry: such a value is skipped, and
/// an entry that is not an object reads as empty.
struct CredentialsVisitor {
    loose: bool,
}

impl CredentialsVisitor {
    fn other<E: serde::de::Error>(&self, u: serde::de::Unexpected) -> Result<Credentials, E> {
        if self.loose { Ok(Credentials::default()) } else { Err(E::invalid_type(u, self)) }
    }
}

impl<'de> serde::de::Visitor<'de> for CredentialsVisitor {
    type Value = Credentials;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a registry credentials object")
    }
    fn visit_unit<E>(self) -> Result<Credentials, E> {
        Ok(Credentials::default())
    }
    fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<Credentials, E> {
        self.other(serde::de::Unexpected::Bool(v))
    }
    fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Credentials, E> {
        self.other(serde::de::Unexpected::Signed(v))
    }
    fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Credentials, E> {
        self.other(serde::de::Unexpected::Unsigned(v))
    }
    fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Credentials, E> {
        self.other(serde::de::Unexpected::Float(v))
    }
    fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Credentials, E> {
        self.other(serde::de::Unexpected::Str(v))
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut s: A) -> Result<Credentials, A::Error> {
        if !self.loose {
            return Err(serde::de::Error::invalid_type(serde::de::Unexpected::Seq, &self));
        }
        while s.next_element::<serde::de::IgnoredAny>()?.is_some() {}
        Ok(Credentials::default())
    }
    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut m: A) -> Result<Credentials, A::Error> {
        let mut c = Credentials::default();
        while let Some(key) = m.next_key::<Field>()? {
            let field = match key {
                Field::Username => &mut c.username,
                Field::Password => &mut c.password,
                Field::Auth => &mut c.auth,
                Field::ServerAddress => &mut c.server_address,
                Field::IdentityToken => &mut c.identity_token,
                Field::RegistryToken => &mut c.registry_token,
                Field::Other => {
                    m.next_value::<serde::de::IgnoredAny>()?;
                    continue;
                }
            };
            let v = if self.loose { m.next_value::<Loose>()?.0 } else { m.next_value::<Option<String>>()? };
            if let Some(v) = v {
                *field = v;
            }
        }
        Ok(c)
    }
}

impl Credentials {
    /// Decodes an `X-Registry-Auth` header. Empty or unreadable means none.
    pub fn from_header(header: &str) -> Option<Credentials> {
        let json = crate::b64::decode(header.trim())?;
        let mut c: Credentials = serde_json::from_slice(&json).ok()?;
        if c.username.is_empty() && !c.auth.is_empty() {
            let pair = crate::b64::decode(&c.auth).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
            if let Some((u, p)) = pair.split_once(':') {
                c.username = u.to_owned();
                c.password = p.to_owned();
            }
        }
        (!c.username.is_empty() || !c.identity_token.is_empty() || !c.registry_token.is_empty()).then_some(c)
    }

    fn basic(&self) -> Option<String> {
        (!self.username.is_empty()).then(|| format!("Basic {}", crate::b64::encode(format!("{}:{}", self.username, self.password).as_bytes())))
    }
}

/// A client is cheap: the connection pool, the tokens and what each
/// registry's auth challenge said are shared by the whole process (below),
/// so the next pull skips the handshakes and token round trips this one made.
#[derive(Debug)]
pub struct Client {
    agent: ureq::Agent,
    credentials: Option<Credentials>,
    settings: RegistrySettings,
    routes: Arc<Mutex<HashMap<String, String>>>,
    /// `Some` overrides the process's mirror source: what tests set, and
    /// `Vec::new()` for the client a mirror is asked with.
    mirrors: Option<Vec<Mirror>>,
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

/// Where the program decides the proxy: `None` leaves ureq's default (the
/// `HTTPS_PROXY` environment), `Some(None)` is no proxy, `Some(Some((url,
/// skip)))` a proxy and the hosts that bypass it.
pub type ProxySource = fn() -> Option<Option<(String, Vec<String>)>>;
static PROXY_SOURCE: std::sync::OnceLock<ProxySource> = std::sync::OnceLock::new();

/// Called once by the daemon, so every client follows its proxy settings.
pub fn set_proxy_source(f: ProxySource) {
    let _ = PROXY_SOURCE.set(f);
}

/// Where the program reads its Docker Hub mirrors from: the daemon's
/// Settings, installed once at startup as the proxy source is. They apply
/// to pulls only, and to `docker.io` only.
pub type MirrorSource = fn() -> Vec<Mirror>;
static MIRROR_SOURCE: std::sync::OnceLock<MirrorSource> = std::sync::OnceLock::new();

/// Called once by the daemon, so every pull tries the configured mirrors.
pub fn set_mirror_source(f: MirrorSource) {
    let _ = MIRROR_SOURCE.set(f);
}

static SETTINGS_SOURCE: std::sync::OnceLock<fn() -> (RegistrySettings, Vec<Mirror>)> = std::sync::OnceLock::new();

/// Installed once by the daemon. Each client snapshots validated settings.
pub fn set_registry_settings_source(f: fn() -> (RegistrySettings, Vec<Mirror>)) {
    let _ = SETTINGS_SOURCE.set(f);
}

type ProxyChoice = Option<Option<(String, Vec<String>)>>;

fn proxy(chosen: ProxyChoice) -> Option<Option<ureq::Proxy>> {
    let Some((url, skip)) = chosen? else { return Some(None) };
    let parsed = ureq::Proxy::new(&url).ok()?;
    let mut b = ureq::Proxy::builder(parsed.protocol()).host(parsed.host()).port(parsed.port());
    if let Some(u) = parsed.username() {
        b = b.username(u);
    }
    if let Some(p) = parsed.password() {
        b = b.password(p);
    }
    for s in &skip {
        b = b.no_proxy(s);
    }
    b.build().ok().map(Some)
}

fn realm_is_secure(realm: &str, registry: &str) -> bool {
    if realm.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) {
        return true;
    }
    realm.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("http://"))
        && crate::reference::is_local(registry)
        && realm.parse::<ureq::http::Uri>().ok().and_then(|u| u.authority().map(|a| a.host().to_owned())).is_some_and(|h| crate::reference::is_local(&h))
}

/// Whether a response that ended at `final_url` came from the registry at
/// `base`: the same scheme, host and port, or the same host moved up from
/// http to https (the default ports 80 to 443, or the same explicit port),
/// which is the registry upgrading the connection, not handing it to anyone.
/// A different host, a different port, or https down to http is not
/// (adapted from Kiri-119: a redirect target's challenge never gets the
/// registry's credentials).
fn is_own_origin(final_url: &str, base: &str) -> bool {
    let (Some(f), Some(b)) = (origin_of(final_url), origin_of(base)) else { return false };
    f == b || (!b.0 && f.0 && f.1 == b.1 && (f.2 == b.2 || (b.2 == 80 && f.2 == 443)))
}

/// The scheme (https or not), host and port a URL names, with the default
/// port of its scheme when it has none.
fn origin_of(url: &str) -> Option<(bool, String, u16)> {
    let uri: ureq::http::Uri = url.parse().ok()?;
    let https = match uri.scheme_str()?.to_ascii_lowercase().as_str() {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    let host = uri.host()?.to_ascii_lowercase();
    Some((https, host, uri.port_u16().unwrap_or(if https { 443 } else { 80 })))
}

/// How long an idle connection waits in the pool for the next request.
/// Registries and their CDNs keep one open about a minute or more, and a
/// reused connection saves the TCP and TLS handshakes: two round trips,
/// 400 ms to Docker Hub from Europe, per host per pull.
const IDLE: Duration = Duration::from_secs(90);

/// The process's one agent, so its connection pool outlives a pull. It is
/// built again only when the proxy settings or the registry settings change.
fn shared_agent(settings: &RegistrySettings) -> ureq::Agent {
    static AGENT: Mutex<Option<(ProxyChoice, RegistrySettings, ureq::Agent)>> = Mutex::new(None);
    let chosen = PROXY_SOURCE.get().and_then(|f| f());
    let mut slot = AGENT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((c, policy, agent)) = slot.as_ref()
        && *c == chosen && policy == settings
    {
        return agent.clone();
    }
    let mut cfg = ureq::Agent::config_builder()
        // Verified by the platform (the macOS trust settings, the Windows
        // store, the Linux system roots), with its own distrust and
        // revocation rules: owner commit 64abbba1. A registry's own CA from
        // the settings, and the hosts allowed to skip verification, are
        // chosen per connection (connect.rs).
        .tls_config(platform_tls())
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(15)))
        .max_idle_age(IDLE)
        // Parallel layer downloads each hold a connection to the registry
        // and one to its CDN; keep them all for the next pull.
        .max_idle_connections(32)
        .max_idle_connections_per_host(settings.max_downloads().max(settings.max_uploads()) * 2)
        .user_agent(concat!("asagiri/", env!("CARGO_PKG_VERSION")));
    if let Some(p) = proxy(chosen.clone()) {
        cfg = cfg.proxy(p);
    }
    // Happy Eyeballs rather than ureq's one address after another, so an
    // IPv6 address without a working route does not stall the pull.
    let agent = ureq::Agent::with_parts(cfg.build(), crate::connect::registry_connector(settings.clone()), ureq::unversioned::resolver::DefaultResolver::default());
    *slot = Some((chosen, settings.clone(), agent.clone()));
    agent
}

/// TLS verified by the platform's verifier (rustls-platform-verifier through
/// ureq), not a root list of Asagiri's: what the registry, update and tools
/// clients use (owner commit 64abbba1).
pub fn platform_tls() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build()
}

/// Bearer tokens (and Basic answers) by registry, repository, actions and
/// who asked, with when each stops being used. A registry says how long a
/// token lasts (`expires_in`, 60 s if it doesn't; Docker Hub gives 300 s).
static TOKENS: std::sync::LazyLock<Mutex<HashMap<String, (String, Instant)>>> = std::sync::LazyLock::new(Default::default);

/// Each registry's last bearer challenge without its scope, so a pull from
/// a registry seen before asks for its token straight away instead of
/// first sending a request only to be told where the token server is.
static CHALLENGES: std::sync::LazyLock<Mutex<HashMap<String, String>>> = std::sync::LazyLock::new(Default::default);

/// What Docker Hub answers every anonymous request with, so even the first
/// pull from it can fetch the token while it connects to the registry. If
/// Hub ever changes it, the registry's own challenge takes over.
const DOCKER_HUB_CHALLENGE: &str = r#"Bearer realm="https://auth.docker.io/token",service="registry.docker.io""#;

/// Manifests fetched by digest, which never change: re-pulling an image
/// (after `rmi`, or the same image under another tag) skips that round trip.
/// Kept per repository and per who asked (`manifest_key`), so a manifest
/// read with one repository's access, or with credentials, is not handed
/// out for another repository or to an anonymous pull.
static MANIFESTS: std::sync::LazyLock<Mutex<ManifestCache>> = std::sync::LazyLock::new(Default::default);

#[derive(Default)]
struct ManifestCache {
    by_digest: HashMap<String, (Vec<u8>, String)>,
    bytes: usize,
}

impl ManifestCache {
    /// Real manifests are a few KB; this holds hundreds.
    const MAX_BYTES: usize = 4 << 20;

    fn get(&self, key: &str) -> Option<(Vec<u8>, String)> {
        self.by_digest.get(key).cloned()
    }

    /// Keeps `bytes` under `key` if they are what `digest` names.
    fn put(&mut self, key: &str, digest: &str, bytes: &[u8], media_type: &str) {
        if bytes.len() > Self::MAX_BYTES || sha256_digest(bytes) != digest {
            return;
        }
        if self.bytes + bytes.len() > Self::MAX_BYTES {
            self.by_digest.clear();
            self.bytes = 0;
        }
        if self.by_digest.insert(key.to_owned(), (bytes.to_vec(), media_type.to_owned())).is_none() {
            self.bytes += bytes.len();
        }
    }
}

/// The longest a token is used, whatever the registry says: its
/// `expires_in` is untrusted, and `u64::MAX` seconds overflowed the
/// deadline (a panic, so the daemon went down).
const MAX_TOKEN_TTL: Duration = Duration::from_secs(3600);

/// How long to use a token the registry says lasts `ttl`: a little less,
/// so one is not sent just as it runs out, and never over an hour.
fn token_lifetime(ttl: Duration) -> Duration {
    let ttl = ttl.min(MAX_TOKEN_TTL);
    ttl - ttl / 10
}

/// A bearer challenge reduced to its realm and service: the scope it named
/// was for the repository that request was about.
fn without_scope(challenge: &str) -> Option<String> {
    if !challenge.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("bearer ")) {
        return None;
    }
    let p = parse_challenge(&challenge[7..]);
    let realm = p.get("realm")?;
    Some(match p.get("service") {
        Some(service) => format!(r#"Bearer realm="{realm}",service="{service}""#),
        None => format!(r#"Bearer realm="{realm}""#),
    })
}

/// Tries a blob download gets in a row without receiving anything.
const BLOB_TRIES: u32 = 5;

/// A failure worth trying again: the network (a reset, a stall, a refused
/// or timed-out connect) or the registry being briefly unwell, not an
/// answer that will be the same next time.
fn transient(e: &Error) -> bool {
    match e {
        Error::Http(_) => true,
        Error::Status { status, .. } => *status >= 500 || *status == 408 || *status == 429,
        Error::Io(e) => {
            // ureq's own errors (a timeout among them) come wrapped.
            if let Some(u) = e.get_ref().and_then(|i| i.downcast_ref::<ureq::Error>()) {
                return matches!(u, ureq::Error::Timeout(_) | ureq::Error::Io(_) | ureq::Error::ConnectionFailed | ureq::Error::HostNotFound);
            }
            matches!(
                e.kind(),
                io::ErrorKind::TimedOut
                    | io::ErrorKind::WouldBlock
                    | io::ErrorKind::ConnectionReset
                    | io::ErrorKind::ConnectionAborted
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::UnexpectedEof
            )
        }
        _ => false,
    }
}

/// Reads the rest of a response, so its connection goes back to the pool
/// instead of being closed (ureq only reuses a connection read to the end).
fn drain(mut resp: ureq::http::Response<ureq::Body>) {
    let _ = resp.body_mut().with_config().limit(64 << 10).read_to_vec();
}

/// A pooled connection the server closed just as it was reused: the request
/// never got an answer and is safe to send again on a new connection.
fn stale(e: &ureq::Error) -> bool {
    matches!(e, ureq::Error::Io(e) if matches!(e.kind(), io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted | io::ErrorKind::BrokenPipe | io::ErrorKind::UnexpectedEof))
}

impl Client {
    pub fn new() -> Client {
        let (settings, mirrors) = match SETTINGS_SOURCE.get() {
            Some(f) => { let (settings, mirrors) = f(); (settings, Some(mirrors)) }
            None => (RegistrySettings::default(), MIRROR_SOURCE.get().map(|f| f())),
        };
        Client { agent: shared_agent(&settings), settings, routes: Arc::default(), credentials: None,
            mirrors }
    }

    /// Override this client's policy without changing process settings.
    pub fn with_registry_settings(mut self, settings: RegistrySettings) -> Client {
        self.agent = shared_agent(&settings);
        self.settings = settings;
        self.routes = Arc::default();
        self
    }

    fn api_base(&self, r: &Reference) -> String {
        self.registry_base(r.api_host())
    }

    fn registry_base(&self, host: &str) -> String {
        if !self.settings.allows_insecure(host) {
            return format!("{}://{host}", if crate::reference::is_local(host) { "http" } else { "https" });
        }
        if self.mirrors.as_ref().is_some_and(|ms| ms.iter().any(|m| m.host == host && m.http)) {
            return format!("http://{host}");
        }
        let mut routes = self.routes.lock().unwrap_or_else(|e| e.into_inner());
        routes.entry(host.into()).or_insert_with(|| {
            // Probe without credentials. HTTPS, including an explicitly
            // allowed self-signed certificate, wins over plain HTTP. A real
            // HTTP response (even 401/500) never causes a downgrade.
            let https = format!("https://{host}");
            let result = self.agent.get(format!("{https}/v2/")).config()
                .timeout_connect(Some(Duration::from_secs(3))).timeout_global(Some(Duration::from_secs(5))).build().call();
            if result.is_ok() { https } else { format!("http://{host}") }
        }).clone()
    }

    /// Who the tokens are for: a fingerprint of the credentials, so one
    /// user's token is never sent for another, or for an anonymous pull.
    fn who(&self) -> String {
        match &self.credentials {
            None => "-".into(),
            Some(c) => sha256_digest(format!("{}\0{}\0{}\0{}", c.username, c.password, c.identity_token, c.registry_token).as_bytes()),
        }
    }

    fn token_key(&self, r: &Reference, actions: &str) -> String {
        format!("{}/{} {actions} {}", r.registry, r.repository, self.who())
    }

    fn manifest_key(&self, r: &Reference, reference: &str) -> String {
        format!("{}/{}@{reference} {}", r.registry, r.repository, self.who())
    }

    fn cached_token(key: &str) -> Option<String> {
        let mut tokens = TOKENS.lock().unwrap_or_else(|e| e.into_inner());
        match tokens.get(key) {
            Some((header, until)) if Instant::now() < *until => Some(header.clone()),
            Some(_) => {
                tokens.remove(key);
                None
            }
            None => None,
        }
    }

    fn remember_token(key: String, header: String, ttl: Duration) {
        let mut tokens = TOKENS.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        tokens.retain(|_, (_, until)| now < *until);
        let Some(until) = now.checked_add(token_lifetime(ttl)) else { return };
        tokens.insert(key, (header, until));
    }

    /// Before a pull's first request: when there is no token for it yet but
    /// the registry's challenge is known, gets the token while a connection
    /// to the registry opens, rather than connecting, being refused and
    /// only then asking for a token. Saves a round trip and overlaps the
    /// handshakes. A failed token is left to the usual path, which reports
    /// it; a registry that cannot be reached at all is reported at once,
    /// rather than waiting out the connect timeout a second time.
    fn warm_up(&self, r: &Reference, actions: &str) -> Result<(), Error> {
        let key = self.token_key(r, actions);
        if self.credentials.as_ref().is_some_and(|c| !c.registry_token.is_empty()) || Self::cached_token(&key).is_some() {
            return Ok(());
        }
        let known = CHALLENGES.lock().unwrap_or_else(|e| e.into_inner()).get(&r.registry).cloned();
        let Some(challenge) = known.or_else(|| (r.registry == "docker.io").then(|| DOCKER_HUB_CHALLENGE.to_owned())) else { return Ok(()) };
        let url = format!("{}/v2/", self.api_base(r));
        std::thread::scope(|s| {
            // Two connections: after the manifests, the config and the first
            // layer are fetched at once.
            let connections: Vec<_> = (0..2).map(|_| s.spawn(|| self.agent.get(&url).call().map(drain))).collect();
            if let Ok((header, ttl)) = self.answer(&challenge, &format!("repository:{}:{actions}", r.repository), &r.registry) {
                Self::remember_token(key, header, ttl);
            }
            let mut failed = None;
            for c in connections {
                match c.join() {
                    Ok(Ok(())) => return Ok(()),
                    Ok(Err(e)) => failed = Some(e),
                    Err(_) => {}
                }
            }
            failed.map_or(Ok(()), |e| Err(e.into()))
        })
    }

    /// The same client, authenticating as `credentials`.
    pub fn with_credentials(mut self, credentials: Option<Credentials>) -> Client {
        self.credentials = credentials;
        self
    }

    /// This client tries `mirrors` before Docker Hub, whatever the daemon's
    /// settings say; `with_mirrors(Vec::new())` turns them off for it.
    pub fn with_mirrors(mut self, mirrors: Vec<Mirror>) -> Client {
        self.mirrors = Some(mirrors);
        self
    }

    fn mirrors(&self) -> Vec<Mirror> {
        match &self.mirrors {
            Some(mirrors) => mirrors.clone(),
            None => MIRROR_SOURCE.get().map(|f| f()).unwrap_or_default(),
        }
    }

    /// The same connection pool and no credentials: what a mirror is asked
    /// with, so a Docker Hub sign-in never leaves for a third party's
    /// registry. Mirrors serve public images; one that needs a login is not
    /// supported.
    fn anonymous(&self) -> Client {
        for mirror in self.mirrors().iter().filter(|m| m.http) {
            if mirror.is_local() || self.settings.allows_insecure(&mirror.host) {
                self.routes.lock().unwrap_or_else(|e| e.into_inner()).insert(mirror.host.clone(), format!("http://{}", mirror.host));
            }
        }
        Client { agent: self.agent.clone(), settings: self.settings.clone(), routes: self.routes.clone(),
            credentials: None, mirrors: Some(Vec::new()) }
    }

    /// The references a pull of `name` tries, in order: the configured
    /// mirrors of Docker Hub, then Docker Hub itself. Only Hub is mirrored,
    /// as with Docker's `registry-mirrors`. A pull signed in to Docker Hub
    /// asks the mirrors only for its official images (`library/…`, all
    /// public): any other repository may be the person's private one, whose
    /// name a mirror must not learn and whose content it must not stand in
    /// for. Docker asks the mirrors for those too.
    fn targets(&self, name: &Reference) -> Vec<Reference> {
        let mut targets: Vec<Reference> = Vec::new();
        let private_maybe = self.credentials.is_some() && !name.repository.starts_with("library/");
        if name.registry == "docker.io" && !private_maybe {
            for mirror in self.mirrors() {
                let target = name.via(&mirror.host, mirror.prefix.as_deref());
                if !targets.contains(&target) {
                    targets.push(target);
                }
            }
        }
        targets.push(name.clone());
        targets
    }

    /// Pulls `reference` for `platform` into `store` and records it in the
    /// image index. Layers already in the store are not downloaded again.
    pub fn pull(
        &self,
        store: &Store,
        reference: &Reference,
        platform: &Platform,
        progress: &(dyn Fn(Progress) + Sync),
    ) -> Result<Image, Error> {
        self.pull_with(store, reference, platform, progress, &Cancel::new())
    }

    /// [`Client::pull`] that `cancel` can stop from another thread: it then
    /// ends with [`Error::Cancelled`], its downloads stopped and no image
    /// recorded. Layers it finished stay in the store, for the next pull.
    /// Docker Hub is asked through the configured mirrors first, in order;
    /// the image keeps the name it was asked for.
    pub fn pull_with(
        &self,
        store: &Store,
        reference: &Reference,
        platform: &Platform,
        progress: &(dyn Fn(Progress) + Sync),
        cancel: &Cancel,
    ) -> Result<Image, Error> {
        self.pull_tee(store, reference, platform, progress, cancel, None)
    }

    /// [`Client::pull_with`], each layer's blob also given to `tee` as it
    /// downloads (see [`LayerTee`]). The sinks are settled once the image's
    /// config is in and every blob checked, in parallel; the pull returns
    /// when they are.
    pub fn pull_tee(
        &self,
        store: &Store,
        reference: &Reference,
        platform: &Platform,
        progress: &(dyn Fn(Progress) + Sync),
        cancel: &Cancel,
        tee: Option<&dyn LayerTee>,
    ) -> Result<Image, Error> {
        let targets = self.targets(reference);
        self.pull_from_tee(store, reference, &targets, platform, progress, cancel, tee)?.record(store, cancel)
    }

    /// Downloads an image without publishing its name in the image index.
    /// Callers that install its layers first record it only after that succeeds.
    pub fn fetch_with(
        &self,
        store: &Store,
        reference: &Reference,
        platform: &Platform,
        progress: &(dyn Fn(Progress) + Sync),
        cancel: &Cancel,
    ) -> Result<Image, Error> {
        Ok(self.fetch_tee(store, reference, platform, progress, cancel, None)?.0)
    }

    /// [`Client::fetch_with`] with [`Client::pull_tee`]'s `tee`. Every blob
    /// the image names stays held ([`Pin`]) until the pins returned with it
    /// are dropped, so a caller that records the image later can keep a
    /// concurrent removal from deleting one before it has.
    pub fn fetch_tee(
        &self,
        store: &Store,
        reference: &Reference,
        platform: &Platform,
        progress: &(dyn Fn(Progress) + Sync),
        cancel: &Cancel,
        tee: Option<&dyn LayerTee>,
    ) -> Result<(Image, Vec<Pin>), Error> {
        let targets = self.targets(reference);
        let fetched = self.pull_from_tee(store, reference, &targets, platform, progress, cancel, tee)?;
        Ok((fetched.image, fetched.pins))
    }

    /// [`Client::fetch_with`] over an explicit list of references: the first
    /// that resolves the image and gives all of its layers is where it comes
    /// from. `name` is the reference returned on the image, which is not
    /// recorded here.
    #[cfg(test)]
    fn pull_from(
        &self,
        store: &Store,
        name: &Reference,
        targets: &[Reference],
        platform: &Platform,
        progress: &(dyn Fn(Progress) + Sync),
        cancel: &Cancel,
    ) -> Result<Image, Error> {
        Ok(self.pull_from_tee(store, name, targets, platform, progress, cancel, None)?.image)
    }

    #[allow(clippy::too_many_arguments)]
    fn pull_from_tee(
        &self,
        store: &Store,
        name: &Reference,
        targets: &[Reference],
        platform: &Platform,
        progress: &(dyn Fn(Progress) + Sync),
        cancel: &Cancel,
        tee: Option<&dyn LayerTee>,
    ) -> Result<Fetched, Error> {
        let _on = cancel.enter();
        let mut last: Option<Error> = None;
        for target in targets {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            // A mirror is asked without the user's Docker Hub credentials;
            // the official registry is asked with them. The layers come from
            // where the manifest did, asked the same way.
            let mirror = target.registry != name.registry;
            let anonymous = mirror.then(|| self.anonymous());
            let client = anonymous.as_ref().unwrap_or(self);
            // A mirror that fails anywhere in the pull (no manifest, a layer
            // missing or wrong, an image for another platform) hands it to
            // the next, and Docker Hub last.
            let pulled = client.resolve(target, platform, cancel).and_then(|r| client.download_layers(store, name, &r, platform, progress, cancel, tee));
            match pulled {
                Ok(fetched) => {
                    if mirror {
                        progress(Progress::FromMirror { mirror: target.registry.clone() });
                    }
                    return Ok(fetched);
                }
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(_) if cancel.is_cancelled() => return Err(Error::Cancelled),
                Err(e) if mirror => {
                    progress(Progress::MirrorFallback { mirror: target.registry.clone(), reason: printable(&e.to_string()) });
                    last = Some(e);
                }
                Err(e) => return Err(not_found(e, name)),
            }
        }
        let e = last.unwrap_or_else(|| Error::Manifest("no registry to pull from".into()));
        Err(not_found(e, name))
    }

    /// Reads the manifest for `r` and picks this platform's: the first half
    /// of a pull, before anything is downloaded. Errors are raw registry
    /// replies; the caller turns the last one into `docker pull`'s wording.
    fn resolve(&self, r: &Reference, platform: &Platform, cancel: &Cancel) -> Result<Resolved, Error> {
        let _on = cancel.enter();
        let stopped = |e: Error| if cancel.is_cancelled() { Error::Cancelled } else { e };
        self.warm_up(r, "pull").map_err(stopped)?;
        let (bytes, media_type) = self.manifest_with(r, &r.reference, Some(cancel)).map_err(stopped)?;
        // A pull by digest must get exactly that content, whether it is a
        // single manifest or a multi-arch index. Without this, a registry
        // could answer a pinned digest with any index naming any children.
        if r.is_digest() && sha256_digest(&bytes) != r.reference {
            return Err(Error::Manifest("manifest failed digest check".into()));
        }
        let manifest: Manifest = serde_json::from_slice(&bytes).map_err(|e| Error::Manifest(e.to_string()))?;

        // An index lists one manifest per platform; pick ours and fetch it.
        let index_digest = manifest.manifests.is_some().then(|| sha256_digest(&bytes));
        let (index_bytes, manifest, manifest_bytes, digest) = if let Some(entries) = manifest.manifests {
            let wanted = entries.iter().find(|m| {
                m.platform.as_ref().is_some_and(|p| p.os == platform.os && p.architecture == platform.architecture)
            });
            let Some(entry) = wanted else {
                return Err(Error::NoPlatform {
                    wanted: platform.to_string(),
                    available: entries
                        .iter()
                        .filter_map(|m| m.platform.as_ref())
                        .filter(|p| p.os != "unknown")
                        .map(|p| format!("{}/{}", p.os, p.architecture))
                        .collect(),
                });
            };
            let (entry_bytes, _) = self.manifest_with(r, &entry.digest, Some(cancel)).map_err(stopped)?;
            if sha256_digest(&entry_bytes) != entry.digest {
                return Err(Error::Manifest(format!("manifest {} failed digest check", entry.digest)));
            }
            let m: Manifest = serde_json::from_slice(&entry_bytes).map_err(|e| Error::Manifest(e.to_string()))?;
            (Some(bytes), m, entry_bytes, entry.digest.clone())
        } else {
            if r.is_digest() && sha256_digest(&bytes) != r.reference {
                return Err(Error::Manifest("manifest failed digest check".into()));
            }
            let d = sha256_digest(&bytes);
            (None, manifest, bytes, d)
        };
        Ok(Resolved { target: r.clone(), index_digest, index_bytes, digest, manifest, manifest_bytes, media_type })
    }

    /// The second half of a pull: the config and layers of `resolved`,
    /// downloaded from the registry that resolved it, and recorded under
    /// `name`, the reference the user asked for (recorded by the caller).
    #[allow(clippy::too_many_arguments)]
    fn download_layers(
        &self,
        store: &Store,
        name: &Reference,
        resolved: &Resolved,
        platform: &Platform,
        progress: &(dyn Fn(Progress) + Sync),
        cancel: &Cancel,
        tee: Option<&dyn LayerTee>,
    ) -> Result<Fetched, Error> {
        let Resolved { target, index_digest, index_bytes, digest, manifest, manifest_bytes, media_type } = resolved;
        // Resolving through a mirror was anonymous. Its config and layers
        // must use that same identity, including retries and auth challenges.
        let anonymous = (target.registry != name.registry).then(|| self.anonymous());
        let client = anonymous.as_ref().unwrap_or(self);
        let (Some(config), Some(layers)) = (manifest.config.as_ref(), manifest.layers.as_ref()) else {
            return Err(Error::Manifest(format!("{media_type} has no config or layers")));
        };

        let layers: Vec<Layer> = layers
            .iter()
            .map(|l| Layer { digest: l.digest.clone(), size: l.size, media_type: l.media_type.clone() })
            .collect();
        // The sizes are the registry's word: a total that overflows is no image.
        let total = layers.iter().try_fold(0u64, |sum, l| sum.checked_add(l.size)).ok_or_else(|| Error::Manifest("the layers' sizes add up to more than any image".into()))?;
        // Download missing layers in parallel, with a fixed number of workers
        // pulling from a shared queue, the largest first: the pull takes as
        // long as its slowest stream, so the big layer must not start last.
        let mut queue = layers.iter().collect::<Vec<_>>();
        queue.sort_by_key(|l| l.size);
        let queue = Mutex::new(queue);
        let first_error: Mutex<Option<Error>> = Mutex::new(None);
        // Every reused and newly written blob is held until the image is
        // recorded, so a concurrent tag replacement or removal of another
        // image sharing a blob cannot delete it mid-pull.
        let pins: Mutex<Vec<Pin>> = Mutex::new(Vec::new());
        let sinks: Mutex<Vec<(String, Box<dyn LayerSink>)>> = Mutex::new(Vec::new());
        // Newly downloaded blobs in this pull, cleaned up if `diff_ids` or
        // recording the image rejects it (unless cancelled).
        let fetched: Mutex<Vec<String>> = Mutex::new(Vec::new());
        // Bounded: the manifest declares the size (exactly that many bytes),
        // and a config is small.
        let fetch_config = || -> Result<(), Error> {
            let _on = cancel.enter();
            if let Some(pin) = store.pin_existing(&config.digest, config.size) {
                pins.lock().unwrap_or_else(|e| e.into_inner()).push(pin);
                return Ok(());
            }
            let (_, pin) = client.download_with(store, target, &config.digest, crate::store::MAX_CONFIG, Some(config.size), &|_| {}, cancel)?;
            pins.lock().unwrap_or_else(|e| e.into_inner()).push(pin);
            fetched.lock().unwrap_or_else(|e| e.into_inner()).push(config.digest.clone());
            Ok(())
        };
        // A mirror stands in for Docker Hub: an image for another platform
        // than the one asked is not Hub's answer, and the pull moves on
        // before any layer is fetched. (From the registry itself it is
        // kept, as Docker keeps it.)
        let mirror = (target.registry != name.registry).then(|| target.registry.clone());
        if mirror.is_some() {
            fetch_config().map_err(|e| if cancel.is_cancelled() { Error::Cancelled } else { e })?;
            let cfg: ImageConfig = serde_json::from_slice(&store.read_config(&config.digest)?).map_err(|e| Error::Manifest(e.to_string()))?;
            if cfg.os.as_deref() != Some(platform.os.as_str()) || cfg.architecture.as_deref() != Some(platform.architecture.as_str()) {
                return Err(Error::NoPlatform { wanted: platform.to_string(), available: vec![format!("{}/{}", cfg.os.as_deref().unwrap_or_default(), cfg.architecture.as_deref().unwrap_or_default())] });
            }
        }
        // The layers are announced once the pull will fetch them: a mirror
        // passed over above shows none. Pin any already on disk right away so
        // they stay cached until the workers finish and the image is recorded.
        let mut initial_cached = Vec::with_capacity(layers.len());
        for l in &layers {
            let pin = store.pin_existing(&l.digest, l.size);
            initial_cached.push(pin.is_some());
            if let Some(pin) = pin {
                pins.lock().unwrap_or_else(|e| e.into_inner()).push(pin);
            }
        }
        let cached = initial_cached.iter().filter(|&&c| c).count();
        progress(Progress::Resolved { layers: layers.len(), bytes: total, cached });
        for (l, &cached) in layers.iter().zip(&initial_cached) {
            progress(Progress::Layer { digest: l.digest.clone(), size: l.size, cached });
        }
        std::thread::scope(|s| {
            // From the registry itself the config comes alongside the layers
            // rather than before them: it is small, and fetching it first
            // cost a round trip to the registry and one to its CDN before
            // any layer started.
            if mirror.is_none() {
                s.spawn(|| {
                    if let Err(e) = fetch_config() {
                        first_error.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(e);
                    }
                });
            }
            for _ in 0..self.settings.max_downloads().min(layers.len()) {
                s.spawn(|| {
                    let _on = cancel.enter();
                    loop {
                        let Some(layer) = queue.lock().unwrap_or_else(|e| e.into_inner()).pop() else { return };
                        if cancel.is_cancelled() || first_error.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                            return;
                        }
                        let (cached, result) = if let Some(pin) = store.pin_existing(&layer.digest, layer.size) {
                            pins.lock().unwrap_or_else(|e| e.into_inner()).push(pin);
                            (true, Ok(layer.size))
                        } else {
                            // No more than the manifest says (one byte over is
                            // what tells a longer body from the end), and
                            // exactly that.
                            let on_bytes = |got| progress(Progress::Downloading { digest: layer.digest.clone(), got, size: layer.size });
                            let mut sink = tee.and_then(|t| t.open(layer));
                            match client.download_tee(store, target, &layer.digest, layer.size.saturating_add(1), Some(layer.size), &on_bytes, cancel, &mut sink) {
                                Ok((bytes, pin)) => {
                                    pins.lock().unwrap_or_else(|e| e.into_inner()).push(pin);
                                    if let Some(s) = sink {
                                        sinks.lock().unwrap_or_else(|e| e.into_inner()).push((layer.digest.clone(), s));
                                    }
                                    fetched.lock().unwrap_or_else(|e| e.into_inner()).push(layer.digest.clone());
                                    (false, Ok(bytes))
                                }
                                Err(e) => (false, Err(e)),
                            }
                        };
                        match result {
                            Ok(bytes) => progress(Progress::LayerDone { digest: layer.digest.clone(), bytes, cached }),
                            Err(e) => {
                                first_error.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(e);
                                return;
                            }
                        }
                    }
                });
            }
        });
        // Cancelled: whatever a stopped download said, that's why.
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if let Some(e) = first_error.into_inner().unwrap_or_else(|e| e.into_inner()) {
            return Err(e);
        }
        let mut pins = pins.into_inner().unwrap_or_else(|e| e.into_inner());
        let mut fetched = fetched.into_inner().unwrap_or_else(|e| e.into_inner());

        let cfg_bytes = match store.read_config(&config.digest) {
            Ok(b) => b,
            Err(e) => return Err(Fetched::give_up(store, cancel, &mut pins, &fetched, e.into())),
        };
        let cfg: ImageConfig = match serde_json::from_slice(&cfg_bytes) {
            Ok(c) => c,
            Err(e) => return Err(Fetched::give_up(store, cancel, &mut pins, &fetched, Error::Manifest(e.to_string()))),
        };
        let raw: serde_json::Value = match serde_json::from_slice(&cfg_bytes) {
            Ok(v) => v,
            Err(e) => return Err(Fetched::give_up(store, cancel, &mut pins, &fetched, Error::Manifest(e.to_string()))),
        };
        if let Err(e) = store.check_diff_ids_with(&raw, &layers, &|| cancel.is_cancelled()) {
            return Err(Fetched::give_up(store, cancel, &mut pins, &fetched, e.into()));
        }
        // Each layer unpacked on the way is kept only with the config's
        // diff_id; one the config does not name is given up.
        let diff_ids = cfg.rootfs.as_ref().and_then(|r| r.diff_ids.clone()).unwrap_or_default();
        let sinks = sinks.into_inner().unwrap_or_else(|e| e.into_inner());
        std::thread::scope(|s| {
            for (digest, sink) in sinks {
                let named = layers.iter().position(|l| l.digest == digest).and_then(|i| diff_ids.get(i)).filter(|_| diff_ids.len() == layers.len());
                if let Some(diff_id) = named {
                    s.spawn(move || sink.finish(diff_id));
                }
            }
        });

        let run = cfg.config.unwrap_or_default();
        let image = Image {
            name: name.short(),
            digest: digest.clone(),
            index_digest: index_digest.clone(),
            local_tag: false,
            config_digest: config.digest.clone(),
            size: total,
            layers,
            platform: platform.to_string(),
            created: cfg.created.unwrap_or_default(),
            pulled_at: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            config: RunConfig {
                env: run.env.unwrap_or_default(),
                entrypoint: run.entrypoint.unwrap_or_default(),
                cmd: run.cmd.unwrap_or_default(),
                working_dir: run.working_dir.unwrap_or_default(),
                user: run.user.unwrap_or_default(),
                labels: Some(run.labels.unwrap_or_default()),
            },
            mirror,
        };
        // Keep the registry's exact manifest and multi-arch index bytes in the
        // blob store (serializing the same JSON changes its digest), so the
        // build mirror can serve digest-pinned FROM references
        // (`FROM repo:tag@sha256:…` and `FROM repo@sha256:…`) with matching
        // SHA-256 digests. A kept copy with other bytes is written again.
        let save_result = (|| -> Result<(), Error> {
            let mut save_raw = |d: &str, bytes: &[u8]| -> Result<(), Error> {
                if store.read_config(d).is_ok_and(|cached| cached == bytes)
                    && let Some(pin) = store.pin_existing(d, bytes.len() as u64)
                {
                    pins.push(pin);
                    return Ok(());
                }
                let mut w = store.blob_writer(d)?;
                w.write_all(bytes)?;
                pins.push(w.finish_pinned()?);
                fetched.push(d.to_owned());
                Ok(())
            };
            save_raw(digest, manifest_bytes)?;
            if let (Some(idx_digest), Some(idx_bytes)) = (index_digest.as_deref(), index_bytes.as_deref()) {
                save_raw(idx_digest, idx_bytes)?;
            }
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            store.sync_blobs()?;
            Ok(())
        })();
        if let Err(e) = save_result {
            return Err(Fetched::give_up(store, cancel, &mut pins, &fetched, e));
        }
        Ok(Fetched { image, pins, fetched })
    }

    #[cfg(test)]
    fn manifest(&self, r: &Reference, reference: &str) -> Result<(Vec<u8>, String), Error> {
        self.manifest_with(r, reference, None)
    }

    /// A manifest, from the cache when asked by digest. A transient failure
    /// (a 429 rate limit, a 5xx, the network) is tried again, up to
    /// [`BLOB_TRIES`] times with a growing wait that `cancel` cuts short.
    fn manifest_with(&self, r: &Reference, reference: &str, cancel: Option<&Cancel>) -> Result<(Vec<u8>, String), Error> {
        let by_digest = reference.starts_with("sha256:");
        let key = self.manifest_key(r, reference);
        if by_digest && let Some(hit) = MANIFESTS.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return Ok(hit);
        }
        let mut failed = 0;
        loop {
            if cancel.is_some_and(Cancel::is_cancelled) {
                return Err(Error::Cancelled);
            }
            match self.manifest_uncached(r, reference) {
                Ok((bytes, media_type)) => {
                    if by_digest {
                        MANIFESTS.lock().unwrap_or_else(|e| e.into_inner()).put(&key, reference, &bytes, &media_type);
                    }
                    return Ok((bytes, media_type));
                }
                Err(_) if cancel.is_some_and(Cancel::is_cancelled) => return Err(Error::Cancelled),
                Err(e) if transient(&e) => {
                    failed += 1;
                    if failed >= BLOB_TRIES {
                        return Err(e);
                    }
                    let wait = Duration::from_millis(500 << (failed - 1).min(4));
                    match cancel {
                        Some(c) => c.sleep(wait),
                        None => std::thread::sleep(wait),
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }

    fn manifest_uncached(&self, r: &Reference, reference: &str) -> Result<(Vec<u8>, String), Error> {
        let url = format!("{}/v2/{}/manifests/{reference}", self.api_base(r), r.repository);
        let mut resp = self.get(r, &url, Some(ACCEPT))?;
        let media_type = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let bytes = resp.body_mut().with_config().limit(4 << 20).read_to_vec()?;
        Ok((bytes, media_type))
    }

    /// Streams one blob into the store, verifying its digest. Returns its size.
    #[cfg(test)]
    fn download(&self, store: &Store, r: &Reference, digest: &str, on_bytes: &dyn Fn(u64)) -> Result<u64, Error> {
        Ok(self.download_with(store, r, digest, u64::MAX, None, on_bytes, &Cancel::new())?.0)
    }

    /// Downloads a blob, telling `on_bytes` how much has arrived every
    /// half MB, so a pull can show a progress bar. A connection that drops
    /// or stalls ([`crate::connect::STALL`]) is resumed from where it got to
    /// (a `Range` request; from the start if the server ignores it), as
    /// Docker retries a layer, up to [`BLOB_TRIES`] times in a row without
    /// progress. Refuses bodies over `max` bytes, and one that is not
    /// exactly `want` bytes when given (before it goes into the store), and
    /// stops (removing what it wrote) once `cancel` is.
    #[allow(clippy::too_many_arguments)]
    fn download_with(&self, store: &Store, r: &Reference, digest: &str, max: u64, want: Option<u64>, on_bytes: &dyn Fn(u64), cancel: &Cancel) -> Result<(u64, Pin), Error> {
        self.download_tee(store, r, digest, max, want, on_bytes, cancel, &mut None)
    }

    /// [`Client::download_with`], every byte also written to `sink` while it
    /// takes them. A sink that fails, or a blob that has to start over, is
    /// dropped (it gives up) and the download goes on without it.
    #[allow(clippy::too_many_arguments)]
    fn download_tee(
        &self,
        store: &Store,
        r: &Reference,
        digest: &str,
        max: u64,
        want: Option<u64>,
        on_bytes: &dyn Fn(u64),
        cancel: &Cancel,
        sink: &mut Option<Box<dyn LayerSink>>,
    ) -> Result<(u64, Pin), Error> {
        // A declared size bounds the read too: one byte over it is enough
        // to tell a longer body from the end.
        let max = want.map_or(max, |w| w.saturating_add(1).min(max));
        let url = format!("{}/v2/{}/blobs/{digest}", self.api_base(r), r.repository);
        let mut out = store.blob_writer(digest)?;
        let mut buf = vec![0u8; 256 * 1024];
        let (mut got, mut told) = (0u64, 0u64);
        let mut failed = 0;
        loop {
            let before = got;
            let result = (|| -> Result<(), Error> {
                if cancel.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                let mut resp = self.get_from(r, &url, got)?;
                if got > 0 && resp.status().as_u16() != 206 {
                    // The whole blob again: start over.
                    out = store.blob_writer(digest)?;
                    (got, told) = (0, 0);
                    *sink = None;
                }
                let mut body = resp.body_mut().with_config().limit(max.saturating_sub(got)).reader();
                loop {
                    let n = body.read(&mut buf)?;
                    // A shut-down connection reads as an early end.
                    if cancel.is_cancelled() {
                        return Err(Error::Cancelled);
                    }
                    if n == 0 {
                        return Ok(());
                    }
                    out.write_all(&buf[..n])?;
                    if sink.as_mut().is_some_and(|s| s.write_all(&buf[..n]).is_err()) {
                        *sink = None;
                    }
                    got += n as u64;
                    if got - told >= 512 * 1024 {
                        on_bytes(got);
                        told = got;
                    }
                }
            })();
            match result {
                Ok(()) if want.is_some_and(|w| w != got) => {
                    return Err(Error::Manifest(format!("{digest} is {got} bytes, the manifest says {}", want.unwrap_or_default())));
                }
                Ok(()) => return Ok((got, out.finish_pinned()?)),
                Err(_) if cancel.is_cancelled() => return Err(Error::Cancelled),
                Err(e) if transient(&e) => {
                    failed = if got > before { 1 } else { failed + 1 };
                    if failed >= BLOB_TRIES {
                        return Err(e);
                    }
                    cancel.sleep(Duration::from_millis(500 << (failed - 1).min(4)));
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// GET a blob from byte `from` on (all of it from 0).
    fn get_from(&self, r: &Reference, url: &str, from: u64) -> Result<ureq::http::Response<ureq::Body>, Error> {
        if from == 0 {
            return self.get(r, url, None);
        }
        let resp = self.authed(r, "pull", |auth| {
            let mut req = self.agent.get(url).header("Range", format!("bytes={from}-"));
            if let Some(a) = auth {
                req = req.header("Authorization", a);
            }
            req.call()
        })?;
        ok(resp, url)
    }

    /// GET with registry auth.
    fn get(&self, r: &Reference, url: &str, accept: Option<&str>) -> Result<ureq::http::Response<ureq::Body>, Error> {
        let resp = self.authed(r, "pull", |auth| {
            let send = || {
                let mut req = self.agent.get(url);
                if let Some(a) = accept {
                    req = req.header("Accept", a);
                }
                if let Some(a) = auth {
                    req = req.header("Authorization", a);
                }
                req.call()
            };
            match send() {
                Err(e) if stale(&e) => send(),
                r => r,
            }
        })?;
        ok(resp, url)
    }

    /// Makes a request with registry auth: on a 401 it answers the challenge
    /// (a bearer token for `actions` from the realm, or Basic credentials),
    /// caches the result per repository, and tries once more.
    fn authed(
        &self,
        r: &Reference,
        actions: &str,
        call: impl Fn(Option<&str>) -> Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<ureq::http::Response<ureq::Body>, Error> {
        let key = self.token_key(r, actions);
        let mut resp = None;
        for attempt in 0..2 {
            let header = Self::cached_token(&key).or_else(|| {
                self.credentials.as_ref().filter(|c| !c.registry_token.is_empty()).map(|c| format!("Bearer {}", c.registry_token))
            });
            let rsp = call(header.as_deref())?;
            // A 401 from anywhere but the registry's own origin (a storage
            // host a redirect named) is not the registry asking: its
            // challenge is not answered with the registry's credentials.
            let own = {
                use ureq::ResponseExt;
                is_own_origin(&rsp.get_uri().to_string(), &self.api_base(r))
            };
            if rsp.status().as_u16() == 401 && attempt == 0 && own {
                let challenge = rsp.headers().get("www-authenticate").and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
                drain(rsp);
                let (answer, ttl) = self.answer(&challenge, &format!("repository:{}:{actions}", r.repository), &r.registry).map_err(|e| match e {
                    Error::Status { url, status, body } if url.is_empty() => Error::Status { url: self.api_base(r), status, body },
                    e => e,
                })?;
                if let Some(c) = without_scope(&challenge) {
                    CHALLENGES.lock().unwrap_or_else(|e| e.into_inner()).insert(r.registry.clone(), c);
                }
                Self::remember_token(key.clone(), answer, ttl);
                continue;
            }
            resp = Some(rsp);
            break;
        }
        resp.ok_or_else(|| Error::Status { url: self.api_base(r), status: 401, body: "unauthorized after token refresh".into() })
    }

    /// The `Authorization` header that answers a `WWW-Authenticate` challenge
    /// from `registry`, and how long it lasts.
    fn answer(&self, challenge: &str, default_scope: &str, registry: &str) -> Result<(String, Duration), Error> {
        if challenge.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("basic")) {
            let basic = self.credentials.as_ref().and_then(Credentials::basic).ok_or_else(|| Error::Status {
                url: String::new(),
                status: 401,
                body: "unauthorized: authentication required (docker login)".into(),
            })?;
            return Ok((basic, Duration::from_secs(300)));
        }
        let params = parse_challenge(challenge);
        let scope = params.get("scope").cloned().unwrap_or_else(|| default_scope.to_owned());
        let (token, ttl) = self.token(&params, Some(&scope), registry)?;
        Ok((format!("Bearer {token}"), ttl))
    }

    /// A bearer token from the challenge's realm, as the logged-in user if
    /// any, and how long it lasts.
    fn token(&self, params: &HashMap<String, String>, scope: Option<&str>, registry: &str) -> Result<(String, Duration), Error> {
        let realm = params.get("realm").ok_or_else(|| Error::Http("registry sent no token realm".into()))?;
        let service = params.get("service").map(String::as_str).unwrap_or_default();
        // The registry names the realm, so a registry (or whoever answers for
        // it) could send the credentials anywhere, in the clear: only an https
        // realm gets them, or a loopback realm for a loopback registry.
        let secure = realm_is_secure(realm, registry) || (self.settings.allows_insecure(registry)
            && realm.parse::<ureq::http::Uri>().ok().is_some_and(|u| u.scheme_str() == Some("http")
                && u.authority().is_some_and(|a| a.as_str().eq_ignore_ascii_case(registry))));
        if !secure && self.credentials.is_some() {
            static WARNED: std::sync::Once = std::sync::Once::new();
            WARNED.call_once(|| eprintln!("asagiri: not sending {registry}'s credentials to its token realm {realm}: not https"));
        }
        let creds = self.credentials.as_ref().filter(|_| secure);
        let mut resp = if let Some(c) = creds.filter(|c| !c.identity_token.is_empty()) {
            // An identity token is an OAuth refresh token.
            let mut form = vec![("grant_type", "refresh_token"), ("refresh_token", c.identity_token.as_str()), ("service", service), ("client_id", "asagiri")];
            if let Some(s) = scope {
                form.push(("scope", s));
            }
            self.agent.post(realm.as_str()).send_form(form)?
        } else {
            let mut req = self.agent.get(realm.as_str());
            if let Some(s) = scope {
                req = req.query("scope", s);
            }
            if !service.is_empty() {
                req = req.query("service", service);
            }
            if let Some(c) = creds {
                req = req.query("account", &c.username);
                if let Some(b) = c.basic() {
                    req = req.header("Authorization", &b);
                }
            }
            req.call()?
        };
        let status = resp.status().as_u16();
        if status == 401 || status == 403 {
            return Err(Error::Status { url: realm.clone(), status, body: "unauthorized: incorrect username or password".into() });
        }
        if status != 200 {
            return Err(Error::Status { url: realm.clone(), status, body: String::new() });
        }
        let t: Token = serde_json::from_slice(&resp.body_mut().read_to_vec()?).map_err(|e| Error::Http(e.to_string()))?;
        // The distribution spec: 60 seconds when the server does not say.
        let ttl = Duration::from_secs(t.expires_in.filter(|&s| s > 0).unwrap_or(60));
        Ok((t.token.or(t.access_token).ok_or_else(|| Error::Http("token response had no token".into()))?, ttl))
    }

    /// `docker search`, against Docker Hub's search API.
    pub fn search(&self, term: &str, limit: u32) -> Result<Vec<serde_json::Value>, Error> {
        let url = "https://index.docker.io/v1/search";
        let mut resp = self.agent.get(url).query("q", term).query("n", &limit.to_string()).call()?;
        if resp.status().as_u16() != 200 {
            return Err(Error::Status { url: url.to_owned(), status: resp.status().as_u16(), body: String::new() });
        }
        let body: serde_json::Value = serde_json::from_slice(&resp.body_mut().with_config().limit(4 << 20).read_to_vec()?).map_err(|e| Error::Http(e.to_string()))?;
        Ok(body["results"].as_array().cloned().unwrap_or_default())
    }

    /// A Docker Hub repository's tags, most recently pushed first:
    /// `postgres` gives `latest`, `17-alpine`, `17`… Hub's own API, since
    /// the registry's tag list is unordered and has no dates.
    pub fn hub_tags(&self, repo: &str, limit: u32) -> Result<Vec<String>, Error> {
        let repo = if repo.contains('/') { repo.to_owned() } else { format!("library/{repo}") };
        let url = format!("https://hub.docker.com/v2/repositories/{repo}/tags");
        let mut resp = self.agent.get(&url).query("page_size", &limit.to_string()).query("ordering", "last_updated").call()?;
        if resp.status().as_u16() != 200 {
            return Err(Error::Status { url, status: resp.status().as_u16(), body: String::new() });
        }
        let body: serde_json::Value = serde_json::from_slice(&resp.body_mut().with_config().limit(4 << 20).read_to_vec()?).map_err(|e| Error::Http(e.to_string()))?;
        Ok(body["results"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str().map(str::to_owned)).collect())
    }

    /// A repository's tags from the registry itself (`/v2/<repo>/tags/list`),
    /// for registries other than Docker Hub: GitHub's, ECR's. The list has
    /// no dates, so they are put newest version first by their names, and
    /// the signature and attestation tags (`sha256-….sig`) are left out.
    pub fn tags(&self, r: &Reference, limit: usize) -> Result<Vec<String>, Error> {
        // The list comes a page at a time, in name order: all of it is read
        // (up to `TAG_PAGES` pages) before the newest can be picked out.
        const TAG_PAGES: usize = 20;
        let base = self.api_base(r);
        let mut url = format!("{base}/v2/{}/tags/list?n=1000", r.repository);
        let mut tags: Vec<String> = Vec::new();
        for _ in 0..TAG_PAGES {
            let mut resp = self.get(r, &url, None)?;
            let next = resp.headers().get("link").and_then(|v| v.to_str().ok()).and_then(next_link).map(str::to_owned);
            let body: serde_json::Value = serde_json::from_slice(&resp.body_mut().with_config().limit(4 << 20).read_to_vec()?).map_err(|e| Error::Http(e.to_string()))?;
            tags.extend(body["tags"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).filter(|t| !t.starts_with("sha256-")).map(str::to_owned));
            // Only a next page on the same registry is followed.
            match next {
                Some(n) if n.starts_with("/v2/") => url = format!("{base}{n}"),
                _ => break,
            }
        }
        tags.sort_by(|a, b| version_order(b, a));
        tags.truncate(limit);
        Ok(tags)
    }

    /// What the registry serves for `r` right now, for `GET
    /// /distribution/{name}/json` (the update checks of Watchtower, Arcane,
    /// Portainer): the manifest's or index's
    /// descriptor, and the platforms it is for. Nothing is pulled; for a
    /// single-platform manifest its config is read for the platform.
    pub fn distribution(&self, r: &Reference) -> Result<serde_json::Value, Error> {
        // Inspect the registry even for a previously pulled digest: a deleted
        // manifest or revoked access must not be hidden by the pull cache.
        let (bytes, media_type) = self.manifest_uncached(r, &r.reference).map_err(|e| match e {
            Error::Status { status: 404, .. } => not_found(e, r),
            e => e,
        })?;
        if r.is_digest() && sha256_digest(&bytes) != r.reference {
            return Err(Error::Manifest("manifest failed digest check".into()));
        }
        let manifest: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| Error::Manifest(e.to_string()))?;
        // The platform of a single manifest is in its config. It is only a
        // nicety: the descriptor is what update checks compare, so a config
        // that can't be had (a cache without the blob, a rate limit) leaves
        // the platforms empty instead of failing the answer, as on Docker.
        // Only a well-formed digest goes into the URL.
        let config = match manifest["config"]["digest"].as_str() {
            Some(digest) if manifest["manifests"].is_null() && crate::store::digest_hex(digest).is_ok() => {
                let url = format!("{}/v2/{}/blobs/{digest}", self.api_base(r), r.repository);
                self.get(r, &url, None)
                    .ok()
                    .and_then(|mut resp| resp.body_mut().with_config().limit(4 << 20).read_to_vec().ok())
                    .filter(|body| sha256_digest(body) == digest)
                    .and_then(|body| serde_json::from_slice(&body).ok())
            }
            _ => None,
        };
        Ok(distribution_json(&bytes, &media_type, &manifest, config.as_ref()))
    }

    /// `docker login`: checks the credentials against the registry at
    /// `server` (`https://index.docker.io/v1/`, `ghcr.io`, `localhost:5000`).
    pub fn login(&self, server: &str) -> Result<(), Error> {
        let host = server.trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or_default();
        let host = if host.is_empty() || host == "index.docker.io" || host == "docker.io" { "registry-1.docker.io" } else { host };
        let base = self.registry_base(host);
        let url = format!("{base}/v2/");
        let resp = self.agent.get(&url).call()?;
        let own = {
            use ureq::ResponseExt;
            is_own_origin(&resp.get_uri().to_string(), &base)
        };
        match resp.status().as_u16() {
            200 => Ok(()),
            // A 401 from another origin (a redirect off the registry) is not
            // the registry asking: its challenge gets no credentials.
            401 if !own => Err(Error::Status { url, status: 401, body: "unauthorized: the registry sent the request elsewhere".into() }),
            401 => {
                let challenge = resp.headers().get("www-authenticate").and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
                if challenge.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("basic")) {
                    let (auth, _) = self.answer(&challenge, "", host)?;
                    let again = self.agent.get(&url).header("Authorization", &auth).call()?;
                    return match again.status().as_u16() {
                        200 => Ok(()),
                        s => Err(Error::Status { url, status: s, body: "unauthorized: incorrect username or password".into() }),
                    };
                }
                // A token for no particular repository proves the password.
                self.token(&parse_challenge(&challenge), None, host).map(|_| ())
            }
            s => Err(Error::Status { url, status: s, body: String::new() }),
        }
    }

    /// Uploads `image` as `target` (`docker push`): blobs the registry
    /// lacks, then a manifest. Returns the manifest's digest and size.
    pub fn push(&self, store: &Store, image: &Image, target: &Reference, progress: &(dyn Fn(PushProgress) + Sync)) -> Result<(String, u64), Error> {
        let base = self.api_base(target);
        let repo = &target.repository;
        // The snapshot is checked and sent as the store it was taken from
        // would be (with the builder's checks on, plain-tar layers gzipped).
        let snapshot = store.snapshot_blobs(std::slice::from_ref(image))?;
        let store = &snapshot.0;
        let config_path = store.verified_blob_path(&image.config_digest)?;
        let config_size = std::fs::metadata(&config_path)?.len();
        // Layers go out as BuildKit pushes them: plain-tar ones gzipped
        // (compress.rs); the temporary copies go when `out` does.
        let out: Vec<crate::compress::Outgoing> = image.layers.iter().map(|l| crate::compress::outgoing(store, l)).collect::<io::Result<_>>()?;
        let blobs: Vec<(String, u64, std::path::PathBuf)> = out
            .iter()
            .map(|o| (o.layer.digest.clone(), o.layer.size, o.path.clone()))
            .chain(std::iter::once((image.config_digest.clone(), config_size, config_path)))
            .collect();
        let queue = Mutex::new(blobs);
        let first_error = Mutex::new(None);
        std::thread::scope(|scope| {
            for _ in 0..self.settings.max_uploads() {
                scope.spawn(|| loop {
                    if first_error.lock().unwrap_or_else(|e| e.into_inner()).is_some() { return; }
                    let Some((digest, size, path)) = queue.lock().unwrap_or_else(|e| e.into_inner()).pop() else { return };
                    if let Err(e) = self.upload_blob(&path, target, &base, &digest, size, progress) {
                        first_error.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(e);
                        return;
                    }
                });
            }
        });
        if let Some(e) = first_error.into_inner().unwrap_or_else(|e| e.into_inner()) { return Err(e); }
        let manifest = serde_json::json!({
            "schemaVersion": 2,
            "mediaType": OCI_MANIFEST,
            "config": {"mediaType": "application/vnd.oci.image.config.v1+json", "digest": image.config_digest, "size": config_size},
            "layers": out.iter().map(|o| serde_json::json!({"mediaType": oci_layer_type(&o.layer.media_type), "digest": o.layer.digest, "size": o.layer.size})).collect::<Vec<_>>(),
        });
        let bytes = serde_json::to_vec(&manifest).map_err(|e| Error::Manifest(e.to_string()))?;
        let url = format!("{base}/v2/{repo}/manifests/{}", target.reference);
        let put = self.authed(target, "pull,push", |auth| {
            let mut req = self.agent.put(&url).header("Content-Type", OCI_MANIFEST);
            if let Some(a) = auth {
                req = req.header("Authorization", a);
            }
            req.send(&bytes[..])
        })?;
        ok(put, &url)?;
        Ok((sha256_digest(&bytes), bytes.len() as u64))
    }

    fn upload_blob(&self, path: &std::path::Path, target: &Reference, base: &str, digest: &str, size: u64, progress: &(dyn Fn(PushProgress) + Sync)) -> Result<(), Error> {
        let repo = &target.repository;
        let url = format!("{base}/v2/{repo}/blobs/{digest}");
        let head = self.authed(target, "pull,push", |auth| {
            let mut req = self.agent.head(&url);
            if let Some(a) = auth {
                req = req.header("Authorization", a);
            }
            req.call()
        })?;
        if head.status().as_u16() == 200 {
            progress(PushProgress::Exists { digest: digest.to_owned() });
            return Ok(());
        }
        if head.status().as_u16() != 404 { ok(head, &url)?; }
        progress(PushProgress::Uploading { digest: digest.to_owned(), size });
        // Start an upload session, then send the blob in one PUT.
        let start_url = format!("{base}/v2/{repo}/blobs/uploads/");
        let started = self.authed(target, "pull,push", |auth| {
            let mut req = self.agent.post(&start_url).header("Content-Length", "0");
            if let Some(a) = auth {
                req = req.header("Authorization", a);
            }
            req.send_empty()
        })?;
        let started = ok(started, &start_url)?;
        let location = started.headers().get("location").and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
        let location = if location.starts_with('/') { format!("{base}{location}") } else { location };
        let uri: ureq::http::Uri = location.parse().map_err(|_| Error::Http("registry returned an invalid upload location".into()))?;
        let origin: ureq::http::Uri = base.parse().map_err(|_| Error::Http("invalid registry base".into()))?;
        // A Location is supplied by the registry. Never copy registry
        // credentials to a different authority, or downgrade TLS during
        // an upload. Relative and same-origin absolute locations work.
        if uri.authority() != origin.authority() || uri.scheme() != origin.scheme() || location.contains('#') {
            return Err(Error::Http("registry upload location must use the same origin".into()));
        }
        let put_url = format!("{location}{}digest={digest}", if location.contains('?') { '&' } else { '?' });
        let put = self.authed(target, "pull,push", |auth| {
            let mut f = std::fs::File::open(path).map_err(ureq::Error::Io)?;
            let mut req = self.agent.put(&put_url).header("Content-Type", "application/octet-stream").header("Content-Length", &size.to_string());
            if let Some(a) = auth {
                req = req.header("Authorization", a);
            }
            req.send(ureq::SendBody::from_reader(&mut f))
        })?;
        ok(put, &put_url)?;
        progress(PushProgress::Pushed { digest: digest.to_owned() });
        Ok(())
    }
}

/// Text a remote server sent, safe to print: control characters (a
/// terminal's escape sequences among them) become spaces, and it is cut at
/// 200 characters.
fn printable(text: &str) -> String {
    let mut out: String = text.chars().take(200).map(|c| if c.is_control() { ' ' } else { c }).collect();
    if text.chars().nth(200).is_some() {
        out.push('…');
    }
    out
}

/// Parses `Bearer realm="…",service="…",scope="…"`.
fn parse_challenge(header: &str) -> HashMap<String, String> {
    let rest = match header.get(..7) {
        Some(p) if p.eq_ignore_ascii_case("bearer ") => &header[7..],
        _ => header,
    };
    let mut out = HashMap::new();
    let mut s = rest;
    while let Some(eq) = s.find('=') {
        let key = s[..eq].trim().trim_start_matches(',').trim().to_ascii_lowercase();
        let after = &s[eq + 1..];
        let (value, next) = if let Some(quoted) = after.strip_prefix('"') {
            match quoted.find('"') {
                Some(end) => (&quoted[..end], &quoted[end + 1..]),
                None => (quoted, ""),
            }
        } else {
            match after.find(',') {
                Some(end) => (&after[..end], &after[end..]),
                None => (after, ""),
            }
        };
        out.insert(key, value.to_owned());
        s = next;
    }
    out
}

#[derive(Deserialize)]
struct Token {
    token: Option<String>,
    access_token: Option<String>,
    expires_in: Option<u64>,
}

/// A manifest resolved for one platform, and the registry that answered:
/// a mirror or Docker Hub itself. Its layers are downloaded from `target`.
struct Resolved {
    target: Reference,
    index_digest: Option<String>,
    index_bytes: Option<Vec<u8>>,
    digest: String,
    manifest: Manifest,
    manifest_bytes: Vec<u8>,
    media_type: String,
}

/// An image downloaded and not yet in the image index: every blob it names
/// held ([`Pin`]) while this lives, and the blobs this pull wrote, which go
/// again if the image cannot be recorded.
struct Fetched {
    image: Image,
    pins: Vec<Pin>,
    fetched: Vec<String>,
}

impl Fetched {
    /// Records the image: the last moment a cancel can stop it, after this
    /// it is pulled. The blobs stay held until it is.
    fn record(self, store: &Store, cancel: &Cancel) -> Result<Image, Error> {
        let Fetched { image, mut pins, fetched } = self;
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if let Err(e) = store.put_image(image.clone()) {
            return Err(Self::give_up(store, cancel, &mut pins, &fetched, e.into()));
        }
        drop(pins);
        Ok(image)
    }

    /// A pull that fails after its downloads: unless it was cancelled, the
    /// blobs it wrote that no image uses are removed.
    fn give_up(store: &Store, cancel: &Cancel, pins: &mut Vec<Pin>, fetched: &[String], e: Error) -> Error {
        if cancel.is_cancelled() || matches!(e, Error::Cancelled) {
            return Error::Cancelled;
        }
        pins.clear();
        for d in fetched {
            let _ = store.remove_if_unused(d);
        }
        e
    }
}

/// Either an index (has `manifests`) or an image manifest (has `config` and `layers`).
#[derive(Deserialize)]
struct Manifest {
    manifests: Option<Vec<IndexEntry>>,
    config: Option<Descriptor>,
    layers: Option<Vec<Descriptor>>,
}

#[derive(Deserialize)]
struct IndexEntry {
    digest: String,
    platform: Option<PlatformJson>,
}

#[derive(Deserialize)]
struct PlatformJson {
    os: String,
    architecture: String,
}

#[derive(Deserialize)]
struct Descriptor {
    #[serde(rename = "mediaType", default)]
    media_type: String,
    digest: String,
    size: u64,
}

#[derive(Deserialize)]
struct ImageConfig {
    created: Option<String>,
    config: Option<ContainerConfig>,
    os: Option<String>,
    architecture: Option<String>,
    rootfs: Option<RootFs>,
}

#[derive(Deserialize, Default)]
struct RootFs {
    diff_ids: Option<Vec<String>>,
}

/// Where a pull also sends each layer's blob as it arrives: an engine that
/// unpacks layers during the pull rather than at their first use, so the
/// unpack overlaps the download instead of following it.
pub trait LayerTee: Sync {
    /// A sink for this layer's bytes; None to leave this one to its first use.
    fn open(&self, layer: &Layer) -> Option<Box<dyn LayerSink>>;
}

/// One layer's bytes on their way to an unpack. Dropped without
/// [`LayerSink::finish`] (the pull failed, or the blob had to start over),
/// it gives up and nothing of it is kept.
pub trait LayerSink: Write + Send {
    /// Every byte of the blob was given and checked; `diff_id` is the one
    /// the image's config names for it, which the unpacked tar must have.
    fn finish(self: Box<Self>, diff_id: &str);
}

#[derive(Deserialize, Default)]
struct ContainerConfig {
    #[serde(rename = "Env")]
    env: Option<Vec<String>>,
    #[serde(rename = "Entrypoint")]
    entrypoint: Option<Vec<String>>,
    #[serde(rename = "Cmd")]
    cmd: Option<Vec<String>>,
    #[serde(rename = "WorkingDir")]
    working_dir: Option<String>,
    #[serde(rename = "User")]
    user: Option<String>,
    #[serde(rename = "Labels", default)]
    labels: Option<std::collections::BTreeMap<String, String>>,
}

/// Docker's answer to `GET /distribution/{name}/json`: the descriptor of
/// what the registry served (`bytes`), and its platforms, from the index's
/// entries (all of them, as Docker lists them) or, for a single manifest,
/// from its `config` blob. The manifest's own mediaType comes first, as
/// Docker trusts it over a registry's Content-Type.
fn distribution_json(bytes: &[u8], content_type: &str, manifest: &serde_json::Value, config: Option<&serde_json::Value>) -> serde_json::Value {
    let header = content_type.split(';').next().unwrap_or_default().trim();
    let media_type = manifest["mediaType"].as_str().filter(|m| !m.is_empty()).unwrap_or(header);
    let platform = |p: &serde_json::Value| {
        let text = |k: &str| p[k].as_str().unwrap_or_default().to_owned();
        let mut out = serde_json::json!({"architecture": text("architecture"), "os": text("os")});
        for k in ["variant", "os.version"] {
            if let Some(v) = p[k].as_str().filter(|v| !v.is_empty()) {
                out[k] = v.into();
            }
        }
        if let Some(f) = p["os.features"].as_array().filter(|f| !f.is_empty()) {
            out["os.features"] = f.clone().into();
        }
        out
    };
    let platforms: Vec<serde_json::Value> = match manifest["manifests"].as_array() {
        Some(entries) => entries.iter().map(|m| platform(&m["platform"])).collect(),
        None => config.filter(|c| {
            ["os", "architecture"].iter().any(|k| c[k].as_str().is_some_and(|v| !v.is_empty()))
        }).map(platform).into_iter().collect(),
    };
    // Docker leaves the nil platform slice as null when no platform is known.
    let platforms = if platforms.is_empty() { serde_json::Value::Null } else { platforms.into() };
    serde_json::json!({
        "Descriptor": {"mediaType": media_type, "digest": sha256_digest(bytes), "size": bytes.len()},
        "Platforms": platforms,
    })
}

/// A registry answers a name that doesn't exist with 401 (Docker Hub hides
/// private repositories that way) and a missing tag with 404. Say it as
/// `docker pull` does, not as the raw registry reply; a wrong password stays as it is.
fn not_found(e: Error, r: &Reference) -> Error {
    match e {
        Error::Status { status: 401 | 403, ref body, .. } if !body.contains("incorrect username or password") => {
            let short = r.short();
            let repo = short.rsplit_once(if r.is_digest() { '@' } else { ':' }).map_or(short.as_str(), |(n, _)| n);
            Error::NotFound(format!("pull access denied for {repo}, repository does not exist or may require 'docker login'"))
        }
        Error::Status { status: 404, .. } => Error::NotFound(format!("manifest for {} not found: manifest unknown", r.short())),
        e => e,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Testcontainers' docker-java sends the fields it does not use as
    /// `null`; those read as empty instead of failing the header (#654).
    #[test]
    fn credentials_survive_null_fields() {
        let json = r#"{"username":null,"password":null,"auth":null,"email":null,"serveraddress":null,"identitytoken":"tok"}"#;
        let header = crate::b64::encode(json.as_bytes());
        let c = Credentials::from_header(&header).expect("the header decodes");
        assert_eq!(c.identity_token, "tok");
        assert_eq!(c.username, "");
        // An unknown field such as `email` is still fine, and a header with
        // only nulls is no credentials at all, as an empty one is.
        let only_nulls = crate::b64::encode(r#"{"username":null,"password":null}"#.as_bytes());
        assert!(Credentials::from_header(&only_nulls).is_none());
        assert!(Credentials::from_header("").is_none());
    }

    /// The header as clients send it: base64 of the JSON, URL-safe and
    /// unpadded like docker-java and the CLI.
    fn header(json: &str) -> String {
        crate::b64::encode(json.as_bytes()).replace('+', "-").replace('/', "_").trim_end_matches('=').to_owned()
    }

    /// docker-java serialises every field of its AuthConfig, the ones it
    /// does not use as JSON null; Docker reads null as empty (#654).
    #[test]
    fn credentials_read_null_fields_as_empty() {
        let java = r#"{"username":"me","password":"pw","serveraddress":"registry.example.com","identitytoken":null,"registrytoken":null,"email":null,"stackOrchestrator":null,"auth":null}"#;
        let c = Credentials::from_header(&header(java)).expect("username and password with null fields");
        assert_eq!((c.username.as_str(), c.password.as_str(), c.server_address.as_str()), ("me", "pw", "registry.example.com"));
        assert_eq!(c.basic().as_deref(), Some(format!("Basic {}", crate::b64::encode(b"me:pw")).as_str()));
        assert!(c.identity_token.is_empty() && c.registry_token.is_empty() && c.auth.is_empty());

        // Every field null: no sign-in, so the pull goes anonymous as before.
        let all = r#"{"username":null,"password":null,"auth":null,"serveraddress":null,"identitytoken":null,"registrytoken":null,"email":null}"#;
        assert!(Credentials::from_header(&header(all)).is_none());
        let c: Credentials = serde_json::from_str(all).expect("POST /auth body with every field null");
        assert!(c.username.is_empty() && c.server_address.is_empty());
        // A server address alone, the credential fields null: still no sign-in.
        let addr = r#"{"serveraddress":"registry.example.com","username":null,"password":null,"auth":null,"identitytoken":null,"registrytoken":null}"#;
        assert!(Credentials::from_header(&header(addr)).is_none());

        // Docker reads keys in any case, a null after a value leaves it, and a top-level null is empty.
        let c = Credentials::from_header(&header(r#"{"UserName":"me","PASSWORD":"pw","serverAddress":"r.example","identityToken":"tok","RegistryToken":"rt"}"#)).unwrap();
        assert_eq!((c.username.as_str(), c.password.as_str(), c.server_address.as_str(), c.identity_token.as_str(), c.registry_token.as_str()), ("me", "pw", "r.example", "tok", "rt"));
        let c = Credentials::from_header(&header(r#"{"username":"me","username":null,"password":"pw"}"#)).unwrap();
        assert_eq!(c.username, "me");
        let c: Credentials = serde_json::from_str("null").expect("top-level null is an empty config");
        assert!(c.username.is_empty() && c.server_address.is_empty());

        // Only a username and password.
        let c = Credentials::from_header(&header(r#"{"username":"me","password":"pw"}"#)).unwrap();
        assert_eq!((c.username.as_str(), c.password.as_str(), c.server_address.as_str()), ("me", "pw", ""));

        // A null server address is empty, and the rest is still used.
        let c = Credentials::from_header(&header(r#"{"username":"me","password":"pw","serveraddress":null}"#)).unwrap();
        assert_eq!((c.username.as_str(), c.server_address.as_str()), ("me", ""));

        // identitytoken null beside a password, and a real one with the rest null.
        let c = Credentials::from_header(&header(r#"{"username":"me","password":"pw","identitytoken":null}"#)).unwrap();
        assert_eq!((c.username.as_str(), c.identity_token.as_str()), ("me", ""));
        let c = Credentials::from_header(&header(r#"{"username":null,"password":null,"serveraddress":"ghcr.io","identitytoken":"tok"}"#)).unwrap();
        assert_eq!((c.username.as_str(), c.identity_token.as_str(), c.server_address.as_str()), ("", "tok", "ghcr.io"));
        let c = Credentials::from_header(&header(r#"{"username":null,"registrytoken":"bearer-tok","identitytoken":null}"#)).unwrap();
        assert_eq!(c.registry_token, "bearer-tok");

        // `auth` (base64 user:password) with the username null.
        let auth = format!(r#"{{"username":null,"password":null,"auth":"{}"}}"#, crate::b64::encode(b"me:pw"));
        let c = Credentials::from_header(&header(&auth)).unwrap();
        assert_eq!((c.username.as_str(), c.password.as_str()), ("me", "pw"));

        // Fields Asagiri does not know are ignored, nulls, objects and all.
        let extra = r#"{"username":"me","password":"pw","email":null,"stackOrchestrator":null,"x":{"y":[1,null]},"n":3}"#;
        assert_eq!(Credentials::from_header(&header(extra)).unwrap().username, "me");
    }

    /// Later keys win whatever their case, a null after any spelling leaves
    /// the value, and near-miss keys are not fields.
    #[test]
    fn credentials_keys_in_any_case_last_wins() {
        let c: Credentials = serde_json::from_str(r#"{"serveraddress":"old","ServerAddress":"new","identitytoken":"old","IDENTITYTOKEN":"new"}"#).unwrap();
        assert_eq!((c.server_address.as_str(), c.identity_token.as_str()), ("new", "new"));
        let c: Credentials = serde_json::from_str(r#"{"ServerAddress":"old","serveraddress":"new","IdentityToken":"old","identitytoken":"new"}"#).unwrap();
        assert_eq!((c.server_address.as_str(), c.identity_token.as_str()), ("new", "new"));
        let c: Credentials = serde_json::from_str(r#"{"ServerAddress":"addr","serveraddress":null,"IdentityToken":"tok","identitytoken":null,"IDENTITYTOKEN":null}"#).unwrap();
        assert_eq!((c.server_address.as_str(), c.identity_token.as_str()), ("addr", "tok"));
        // An empty string is a value, so it clears an earlier one.
        let c: Credentials = serde_json::from_str(r#"{"serveraddress":"addr","ServerAddress":""}"#).unwrap();
        assert_eq!(c.server_address, "");
        let c: Credentials = serde_json::from_str(r#"{"user":"a","usernames":"b","user_name":"c","passwordx":"d","identity_token":"e","serveraddres":"f"}"#).unwrap();
        assert!(c.username.is_empty() && c.password.is_empty() && c.identity_token.is_empty() && c.server_address.is_empty());
        let long = format!(r#"{{"{}":"x","username":"me"}}"#, "u".repeat(1 << 16));
        assert_eq!(serde_json::from_str::<Credentials>(&long).unwrap().username, "me");
        assert!(Credentials::from_header(&header("null")).is_none());
    }

    /// Unknown fields are skipped however deep they go; a known field that
    /// is neither a string nor null, or a config that is not an object, is
    /// an error, as Docker's decoder says for X-Registry-Auth.
    #[test]
    fn credentials_unknown_skipped_wrong_types_refused() {
        let c: Credentials = serde_json::from_str(r#"{"Email":{"a":[{"b":{"c":[null,1,"s",true]}}]},"username":"me","Extra":[[],{}],"password":"pw"}"#).unwrap();
        assert_eq!((c.username.as_str(), c.password.as_str()), ("me", "pw"));
        for bad in [r#"{"username":1}"#, r#"{"Password":true}"#, r#"{"serveraddress":{}}"#, r#"{"IdentityToken":[]}"#, r#"{"auth":1.5}"#, r#"{"registrytoken":-1}"#, r#""me""#, "1", "true", "[]", r#"[{"username":"me"}]"#] {
            assert!(serde_json::from_str::<Credentials>(bad).is_err(), "{bad}");
            assert!(Credentials::from_header(&header(bad)).is_none(), "{bad}");
        }
    }

    /// An X-Registry-Config entry: what is not an object is empty, and a
    /// field of the wrong type is skipped, keeping the rest.
    #[test]
    fn loose_credentials_skip_what_does_not_fit() {
        for other in ["null", "1", "-1", "1.5", "true", r#""me""#, "[]", r#"[{"username":"me"}]"#] {
            let LooseCredentials(c) = serde_json::from_str(other).unwrap_or_else(|e| panic!("{other}: {e}"));
            assert!(c.username.is_empty() && c.password.is_empty() && c.auth.is_empty(), "{other}");
        }
        let LooseCredentials(c) = serde_json::from_str(r#"{"username":"me","username":1,"Password":"pw","password":{"x":[1]},"identitytoken":[],"auth":true,"x":{"y":null}}"#).unwrap();
        assert_eq!((c.username.as_str(), c.password.as_str(), c.identity_token.as_str(), c.auth.as_str()), ("me", "pw", "", ""));
        let LooseCredentials(c) = serde_json::from_str(r#"{"identitytoken":"old","IdentityToken":"new","identityToken":null}"#).unwrap();
        assert_eq!(c.identity_token, "new");
    }

    #[test]
    fn credentials_header_reads_every_base64_form() {
        // This password puts both a '+' and a '/' in the standard encoding, so URL-safe differs.
        for pad in ["", " ", "  "] {
            let json = format!(r#"{{"username":"me","password":"x?????>","serveraddress":null,"identitytoken":null}}{pad}"#);
            let std = crate::b64::encode(json.as_bytes());
            let url = std.replace('+', "-").replace('/', "_");
            for form in [std.clone(), std.trim_end_matches('=').to_owned(), url.clone(), url.trim_end_matches('=').to_owned()] {
                let c = Credentials::from_header(&form).unwrap_or_else(|| panic!("{form}"));
                assert_eq!((c.username.as_str(), c.password.as_str()), ("me", "x?????>"), "{form}");
            }
        }
        let e = crate::b64::encode(br#"{"username":"me","password":"x?????>","serveraddress":null,"identitytoken":null}"#);
        assert!(e.contains('+') && e.contains('/'));
    }

    #[test]
    fn credentials_header_empty_or_unreadable_is_none() {
        for bad in ["", "   ", "!!!", "Z", &header("not json"), &header("{"), &header("[]"), &header("null"), &header(r#"{"username":1}"#)] {
            assert!(Credentials::from_header(bad).is_none(), "{bad:?}");
        }
        // Empty strings, as the CLI sends when it sends them, are no sign-in either.
        assert!(Credentials::from_header(&header(r#"{"username":"","password":"","identitytoken":""}"#)).is_none());
    }

    #[test]
    fn a_missing_image_reads_as_docker_says_it() {
        let r = Reference::parse("gall").unwrap();
        let denied = Error::Status { url: "https://registry-1.docker.io/v2/library/gall/manifests/latest".into(), status: 401, body: r#"{"errors":[{"code":"UNAUTHORIZED"}]}"#.into() };
        assert_eq!(not_found(denied, &r).to_string(), "pull access denied for gall, repository does not exist or may require 'docker login'");
        let tag = Reference::parse("alpine:nope").unwrap();
        assert_eq!(not_found(Error::Status { url: String::new(), status: 404, body: String::new() }, &tag).to_string(), "manifest for alpine:nope not found: manifest unknown");
        let wrong = Error::Status { url: String::new(), status: 401, body: "unauthorized: incorrect username or password".into() };
        assert!(matches!(not_found(wrong, &r), Error::Status { status: 401, .. }));
        assert!(matches!(not_found(Error::Status { url: String::new(), status: 500, body: String::new() }, &r), Error::Status { status: 500, .. }));
    }

    #[test]
    fn distribution_answers_as_docker_does() {
        use serde_json::json;
        // An index: every entry's platform, attestations too, as Docker lists them.
        let index = json!({"schemaVersion": 2, "mediaType": "application/vnd.oci.image.index.v1+json", "manifests": [
            {"digest": "sha256:a", "platform": {"architecture": "amd64", "os": "linux"}},
            {"digest": "sha256:b", "platform": {"architecture": "arm64", "os": "linux", "variant": "v8"}},
            {"digest": "sha256:c", "platform": {"architecture": "unknown", "os": "unknown"}}]});
        let bytes = serde_json::to_vec(&index).unwrap();
        let got = distribution_json(&bytes, "application/vnd.oci.image.index.v1+json", &index, None);
        assert_eq!(got["Descriptor"], json!({"mediaType": "application/vnd.oci.image.index.v1+json", "digest": sha256_digest(&bytes), "size": bytes.len()}));
        assert_eq!(got["Platforms"], json!([{"architecture": "amd64", "os": "linux"}, {"architecture": "arm64", "os": "linux", "variant": "v8"}, {"architecture": "unknown", "os": "unknown"}]));
        // A single manifest: the platform comes from its config; its own
        // mediaType wins over a registry's generic Content-Type.
        let single = json!({"schemaVersion": 2, "mediaType": "application/vnd.docker.distribution.manifest.v2+json", "config": {"digest": "sha256:cfg"}});
        let bytes = serde_json::to_vec(&single).unwrap();
        let got = distribution_json(&bytes, "", &single, Some(&json!({"architecture": "arm64", "os": "linux", "rootfs": {}})));
        assert_eq!(got["Descriptor"]["mediaType"], "application/vnd.docker.distribution.manifest.v2+json");
        assert_eq!(got["Platforms"], json!([{"architecture": "arm64", "os": "linux"}]));
        assert_eq!(distribution_json(&bytes, "application/json; charset=utf-8", &single, None)["Platforms"], json!(null));
        assert_eq!(distribution_json(&bytes, "application/json; charset=utf-8", &single, None)["Descriptor"]["mediaType"], "application/vnd.docker.distribution.manifest.v2+json");
        let bare = json!({"schemaVersion": 2, "config": {"digest": "sha256:cfg"}});
        assert_eq!(distribution_json(&serde_json::to_vec(&bare).unwrap(), "application/vnd.oci.image.manifest.v1+json; x=1", &bare, None)["Descriptor"]["mediaType"], "application/vnd.oci.image.manifest.v1+json");
    }

    /// A loopback registry that answers by path: `answer` gives the status,
    /// Content-Type and body for each request; every path asked is kept.
    struct PathServer {
        host: String,
        asked: std::sync::Arc<Mutex<Vec<String>>>,
        accepted: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        stopped: std::sync::Arc<std::sync::atomic::AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Drop for PathServer {
        fn drop(&mut self) {
            self.stopped.store(true, std::sync::atomic::Ordering::Relaxed);
            if let Some(thread) = self.thread.take() {
                thread.join().unwrap();
            }
        }
    }

    fn path_server(answer: impl Fn(&str) -> (u16, &'static str, Vec<u8>) + Send + 'static) -> PathServer {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let asked = std::sync::Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        let accepted = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let connections = accepted.clone();
        let stopped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop = stopped.clone();
        listener.set_nonblocking(true).unwrap();
        let thread = std::thread::spawn(move || {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let (mut c, _) = match listener.accept() {
                    Ok(c) => c,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(e) => panic!("registry accept: {e}"),
                };
                // BSD sockets inherit the listener's nonblocking mode. A
                // temporary lack of request bytes must not look like EOF.
                c.set_nonblocking(false).unwrap();
                connections.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                c.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                c.set_write_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut head = Vec::new();
                let mut b = [0u8; 1];
                while head.len() < 16384 && !head.ends_with(b"\r\n\r\n") && c.read(&mut b).unwrap_or(0) == 1 {
                    head.push(b[0]);
                }
                if !head.ends_with(b"\r\n\r\n") { continue; }
                let line = String::from_utf8_lossy(&head).lines().next().unwrap_or_default().to_owned();
                let path = line.split(' ').nth(1).unwrap_or_default().to_owned();
                seen.lock().unwrap().push(path.clone());
                let (status, ct, body) = answer(&path);
                let auth = if status == 401 { "WWW-Authenticate: Basic realm=\"distribution-test\"\r\n" } else { "" };
                let _ = write!(c, "HTTP/1.1 {status} X\r\nContent-Type: {ct}\r\nContent-Length: {}\r\n{auth}Connection: close\r\n\r\n", body.len());
                let _ = c.write_all(&body);
            }
        });
        PathServer { host, asked, accepted, stopped, thread: Some(thread) }
    }

    #[test]
    fn registry_fixture_waits_for_complete_request_headers() {
        use std::sync::{atomic::Ordering, mpsc};
        let (sent, received) = mpsc::channel();
        let server = path_server(move |path| {
            sent.send(path.to_owned()).unwrap();
            (200, "application/octet-stream", b"complete".to_vec())
        });
        let mut connection = std::net::TcpStream::connect(&server.host).unwrap();
        connection.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        connection.set_write_timeout(Some(Duration::from_secs(2))).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while server.accepted.load(Ordering::Relaxed) == 0 {
            assert!(Instant::now() < deadline, "registry did not accept the connection");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(matches!(received.recv_timeout(Duration::from_millis(100)), Err(mpsc::RecvTimeoutError::Timeout)),
            "registry answered before any request bytes arrived");
        connection.write_all(b"GET /v2/app/manifests/delayed").unwrap();
        assert!(matches!(received.recv_timeout(Duration::from_millis(100)), Err(mpsc::RecvTimeoutError::Timeout)),
            "registry answered a partial request header");
        connection.write_all(b" HTTP/1.1\r\nHost: fixture\r\nConnection: close\r\n\r\n").unwrap();
        assert_eq!(received.recv_timeout(Duration::from_secs(2)).unwrap(), "/v2/app/manifests/delayed");
        let mut response = Vec::new();
        connection.read_to_end(&mut response).unwrap();
        assert!(response.starts_with(b"HTTP/1.1 200 ") && response.ends_with(b"\r\n\r\ncomplete"));
        let mut incomplete = std::net::TcpStream::connect(&server.host).unwrap();
        incomplete.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        incomplete.write_all(b"GET /v2/app/manifests/aborted HTTP/1.1\r\n").unwrap();
        incomplete.shutdown(std::net::Shutdown::Write).unwrap();
        let mut response = Vec::new();
        incomplete.read_to_end(&mut response).unwrap();
        assert!(response.is_empty(), "registry answered a request with incomplete headers");
        assert_eq!(*server.asked.lock().unwrap(), ["/v2/app/manifests/delayed"]);
    }

    // The answer stands without the config: a cache missing the blob (or a
    // rate limit on it) leaves the platforms empty, and a malformed config
    // digest is never put in a URL.
    #[test]
    fn distribution_does_without_the_config() {
        let config = br#"{"architecture":"arm64","os":"linux"}"#.to_vec();
        let cfg_digest = sha256_digest(&config);
        for (case, digest, serve_config) in [("present", cfg_digest.clone(), true), ("missing", cfg_digest.clone(), false), ("malformed", "sha256:../../x?".to_owned(), true)] {
            let manifest = serde_json::to_vec(&serde_json::json!({"schemaVersion": 2, "mediaType": OCI_MANIFEST, "config": {"digest": digest}, "layers": []})).unwrap();
            let (m, c) = (manifest.clone(), config.clone());
            let server = path_server(move |path| {
                if path.contains("/manifests/") {
                    (200, OCI_MANIFEST, m.clone())
                } else if path.contains("/blobs/") && serve_config {
                    (200, "application/octet-stream", c.clone())
                } else {
                    (404, "application/json", b"{}".to_vec())
                }
            });
            let r = Reference::parse(&format!("{}/app:1", server.host)).unwrap();
            let got = test_client().distribution(&r).unwrap_or_else(|e| panic!("{case}: {e}"));
            assert_eq!(got["Descriptor"]["digest"], sha256_digest(&manifest), "{case}");
            assert_eq!(got["Descriptor"]["mediaType"], OCI_MANIFEST, "{case}");
            let platforms = if case == "present" { serde_json::json!([{"architecture": "arm64", "os": "linux"}]) } else { serde_json::json!(null) };
            assert_eq!(got["Platforms"], platforms, "{case}");
            let blobs = server.asked.lock().unwrap().iter().filter(|p| p.contains("/blobs/")).count();
            assert_eq!(blobs, usize::from(case != "malformed"), "{case}: blob requests");
        }
    }

    #[test]
    fn distribution_checks_the_registry_even_after_a_digest_is_cached() {
        use std::sync::{Arc, atomic::{AtomicU16, Ordering}};
        let manifest = br#"{"schemaVersion":2,"mediaType":"application/vnd.oci.image.index.v1+json","manifests":[]}"#.to_vec();
        let digest = sha256_digest(&manifest);
        let status = Arc::new(AtomicU16::new(200));
        let current = status.clone();
        let server = path_server(move |_| (current.load(Ordering::Relaxed), "application/vnd.oci.image.index.v1+json", manifest.clone()));
        let r = Reference::parse(&format!("{}/app@{digest}", server.host)).unwrap();
        let client = test_client();
        client.manifest(&r, &r.reference).unwrap();
        client.manifest(&r, &r.reference).unwrap();
        assert_eq!(server.asked.lock().unwrap().len(), 1, "the pull populated the immutable cache");
        for code in [401, 403, 404] {
            status.store(code, Ordering::Relaxed);
            let result = client.distribution(&r);
            match code {
                404 => assert!(matches!(result, Err(Error::NotFound(_))), "{result:?}"),
                _ => assert!(matches!(result, Err(Error::Status { status, .. }) if status == code), "{result:?}"),
            }
        }
        assert_eq!(server.asked.lock().unwrap().len(), 4, "every inspection contacted the registry");
    }

    #[test]
    fn distribution_rejects_an_incorrect_manifest_digest() {
        let server = path_server(|_| (200, "application/vnd.oci.image.index.v1+json", br#"{"schemaVersion":2,"manifests":[]}"#.to_vec()));
        let r = Reference::parse(&format!("{}/app@sha256:{}", server.host, "a".repeat(64))).unwrap();
        assert!(matches!(test_client().distribution(&r), Err(Error::Manifest(_))));
    }

    #[test]
    fn parses_docker_hub_challenge() {
        let p = parse_challenge(
            r#"Bearer realm="https://auth.docker.io/token",service="registry.docker.io",scope="repository:library/alpine:pull""#,
        );
        assert_eq!(p["realm"], "https://auth.docker.io/token");
        assert_eq!(p["service"], "registry.docker.io");
        assert_eq!(p["scope"], "repository:library/alpine:pull");
        let lower = parse_challenge(r#"bearer realm="https://ghcr.io/token",service="ghcr.io""#);
        assert_eq!(lower["realm"], "https://ghcr.io/token");
        assert_eq!(lower["service"], "ghcr.io");
    }

    #[test]
    fn a_remembered_challenge_drops_the_scope() {
        let hub = r#"Bearer realm="https://auth.docker.io/token",service="registry.docker.io",scope="repository:library/alpine:pull""#;
        assert_eq!(without_scope(hub).as_deref(), Some(DOCKER_HUB_CHALLENGE));
        assert_eq!(without_scope(r#"bearer realm="https://ghcr.io/token""#).as_deref(), Some(r#"Bearer realm="https://ghcr.io/token""#));
        assert_eq!(without_scope(r#"Basic realm="registry""#), None);
        assert_eq!(without_scope(r#"Bearer service="x""#), None);
    }

    #[test]
    fn tokens_are_used_a_little_less_long_than_they_last() {
        assert_eq!(token_lifetime(Duration::from_secs(300)), Duration::from_secs(270));
        assert_eq!(token_lifetime(Duration::from_secs(60)), Duration::from_secs(54));
        // An out-of-range expires_in is clamped, and remembering it cannot panic.
        assert_eq!(token_lifetime(Duration::from_secs(u64::MAX)), Duration::from_secs(3240));
        assert_eq!(token_lifetime(Duration::MAX), Duration::from_secs(3240));
        Client::remember_token("sec-test".into(), "Bearer x".into(), Duration::from_secs(u64::MAX));
        assert!(TOKENS.lock().unwrap().get("sec-test").is_some_and(|(_, until)| *until <= Instant::now() + MAX_TOKEN_TTL));
        let t: Token = serde_json::from_str(r#"{"token":"a","expires_in":300,"issued_at":"2026-10-30T06:00:00Z"}"#).unwrap();
        assert_eq!(t.expires_in, Some(300));
    }

    #[test]
    fn tokens_are_kept_apart_by_who_asked() {
        let r = Reference::parse("alpine").unwrap();
        let anon = Client::new();
        let alice = Client::new().with_credentials(Some(Credentials { username: "alice".into(), password: "a".into(), ..Default::default() }));
        let other = Client::new().with_credentials(Some(Credentials { username: "alice".into(), password: "b".into(), ..Default::default() }));
        let keys = [anon.token_key(&r, "pull"), alice.token_key(&r, "pull"), other.token_key(&r, "pull"), alice.token_key(&r, "pull,push")];
        for (i, a) in keys.iter().enumerate() {
            for b in &keys[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert!(!alice.token_key(&r, "pull").contains("alice"), "the key holds a fingerprint, not the name");
        assert_eq!(anon.token_key(&r, "pull"), Client::new().token_key(&r, "pull"));
        // Cached manifests too: one fetched with credentials is not an
        // anonymous pull's, nor another account's.
        let d = "sha256:0000000000000000000000000000000000000000000000000000000000000000";
        assert_ne!(anon.manifest_key(&r, d), alice.manifest_key(&r, d));
        assert_ne!(alice.manifest_key(&r, d), other.manifest_key(&r, d));
        assert_eq!(anon.manifest_key(&r, d), Client::new().manifest_key(&r, d));
        assert_ne!(anon.manifest_key(&r, d), anon.manifest_key(&Reference::parse("busybox").unwrap(), d));
    }

    #[test]
    fn token_cache_expires() {
        let key = "test.invalid/expiring pull -".to_owned();
        Client::remember_token(key.clone(), "Bearer a".into(), Duration::from_secs(60));
        assert_eq!(Client::cached_token(&key).as_deref(), Some("Bearer a"));
        Client::remember_token(key.clone(), "Bearer b".into(), Duration::ZERO);
        assert_eq!(Client::cached_token(&key), None);
    }

    #[test]
    fn manifest_cache_keeps_only_what_the_digest_names() {
        let mut c = ManifestCache::default();
        let body = br#"{"schemaVersion":2}"#;
        let digest = sha256_digest(body);
        let key = format!("docker.io/library/alpine@{digest}");
        c.put(&key, &digest, b"something else", OCI_MANIFEST);
        assert!(c.get(&key).is_none());
        c.put(&key, &digest, body, OCI_MANIFEST);
        assert_eq!(c.get(&key), Some((body.to_vec(), OCI_MANIFEST.to_owned())));
        assert!(c.get(&format!("docker.io/library/other@{digest}")).is_none());
        c.put(&key, &digest, body, OCI_MANIFEST);
        assert_eq!(c.bytes, body.len());
        // Over the limit, it starts again rather than growing.
        let big = vec![b' '; ManifestCache::MAX_BYTES - 4];
        let big_digest = sha256_digest(&big);
        c.put(&big_digest, &big_digest, &big, OCI_MANIFEST);
        assert!(c.get(&key).is_none());
        assert_eq!(c.bytes, big.len());
    }

    #[test]
    fn credentials_only_use_https_or_a_loopback_realm() {
        assert!(realm_is_secure("https://auth.example.com/token", "registry.example.com"));
        assert!(realm_is_secure("http://127.0.0.1:5000/token", "localhost:5000"));
        assert!(realm_is_secure("http://[::1]:5000/token", "localhost:5000"));
        for (realm, registry) in [
            ("http://auth.example.com/token", "registry.example.com"),
            ("http://auth.example.com/token", "localhost:5000"),
            ("http://127.evil.com/token", "127.evil.com"),
            ("http://192.168.1.10/token", "localhost:5000"),
        ] {
            assert!(!realm_is_secure(realm, registry), "{realm} for {registry}");
        }
    }

    #[test]
    fn only_the_registrys_own_origin_is_answered_with_credentials() {
        assert!(is_own_origin("https://r.lan/v2/x/blobs/sha256:1", "https://r.lan"));
        assert!(is_own_origin("https://R.lan:443/v2/", "https://r.lan"));
        assert!(is_own_origin("https://r.lan/v2/", "http://r.lan"), "moved up to https");
        assert!(is_own_origin("https://r.lan:5000/v2/", "http://r.lan:5000"));
        for (from, base) in [
            ("https://storage.example.com/blob", "https://r.lan"),
            ("http://r.lan/v2/", "https://r.lan"),
            ("https://r.lan:5001/v2/", "https://r.lan:5000"),
            ("ftp://r.lan/v2/", "ftp://r.lan/v2/"),
            ("not a url", "https://r.lan"),
        ] {
            assert!(!is_own_origin(from, base), "{from} for {base}");
        }
    }

    /// A registry on loopback serving one blob: `answer` gets each request's
    /// `Range` start (0 without one) and the connection, and writes the reply.
    fn blob_server(answer: impl Fn(u64, &mut std::net::TcpStream) + Send + Sync + 'static) -> (String, std::thread::JoinHandle<Vec<u64>>) {
        let answer = std::sync::Arc::new(answer);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let served = std::thread::spawn(move || {
            let mut seen = Vec::new();
            listener.set_nonblocking(true).unwrap();
            let end = Instant::now() + Duration::from_secs(20);
            while Instant::now() < end {
                let Ok((mut c, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                };
                c.set_nonblocking(false).unwrap();
                let mut head = Vec::new();
                let mut b = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && c.read(&mut b).unwrap_or(0) == 1 {
                    head.push(b[0]);
                }
                let head = String::from_utf8_lossy(&head).to_lowercase();
                if head.starts_with("quit") || head.is_empty() {
                    break;
                }
                let from = head.lines().find_map(|l| l.strip_prefix("range: bytes=")).and_then(|r| r.trim_end_matches('-').parse().ok()).unwrap_or(0);
                seen.push(from);
                // Each on its own, so a stalled answer does not hold up the next.
                let answer = answer.clone();
                std::thread::spawn(move || answer(from, &mut c));
            }
            seen
        });
        (host, served)
    }

    fn quit(host: &str) {
        let _ = std::net::TcpStream::connect(host).and_then(|mut c| c.write_all(b"QUIT\r\n\r\n"));
    }

    fn test_client() -> Client {
        let cfg = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .tls_config(crate::tls_config(&crate::roots::trusted()))
            .build();
        let agent = ureq::Agent::with_parts(cfg, crate::connect::connector_with(Duration::from_millis(300)), ureq::unversioned::resolver::DefaultResolver::default());
        Client { agent, ..Client::new() }
    }

    /// A registry that takes every push: blobs are missing until put, and
    /// it records what it was sent, by digest. `QUIT` ends it.
    fn push_server() -> (String, std::thread::JoinHandle<HashMap<String, Vec<u8>>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let served = std::thread::spawn(move || {
            let mut blobs = HashMap::new();
            'conns: for c in listener.incoming() {
                let mut c = std::io::BufReader::new(c.unwrap());
                let mut head = String::new();
                let mut line = String::new();
                while line != "\r\n" {
                    line.clear();
                    if std::io::BufRead::read_line(&mut c, &mut line).unwrap_or(0) == 0 {
                        continue 'conns;
                    }
                    head.push_str(&line);
                }
                let first = head.lines().next().unwrap_or_default().to_owned();
                if first.starts_with("QUIT") {
                    break 'conns;
                }
                let len: usize = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|v| v.trim().parse().unwrap())).unwrap_or(0);
                let mut body = vec![0u8; len];
                std::io::Read::read_exact(&mut c, &mut body).unwrap();
                let path = first.split(' ').nth(1).unwrap_or_default().to_owned();
                let reply = if first.starts_with("HEAD") {
                    "HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
                } else if first.starts_with("POST") {
                    "HTTP/1.1 202 Accepted\r\nLocation: /v2/t/blobs/uploads/1\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
                } else {
                    if !path.contains("/manifests/") {
                        blobs.insert(path.split("digest=").nth(1).unwrap_or_default().to_owned(), body);
                    }
                    "HTTP/1.1 201 Created\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
                };
                std::io::Write::write_all(c.get_mut(), reply.as_bytes()).unwrap();
            }
            blobs
        });
        (host, served)
    }

    /// The image removed while it is being pushed (its tag deleted by
    /// another client): the push still sends every blob it began with.
    #[test]
    fn a_push_keeps_its_blobs_while_the_image_is_removed() {
        use std::io::Write as _;
        let root = std::env::temp_dir().join(format!("asagiri-push-rm-test-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let put = |bytes: &[u8]| {
            let mut w = store.ingest().unwrap();
            w.write_all(bytes).unwrap();
            w.finish().unwrap()
        };
        let (layer, size) = put(b"\x1f\x8bnot really gzip");
        let config = serde_json::json!({"os": "linux", "architecture": "amd64", "config": {}});
        let (cfg, _) = put(&serde_json::to_vec(&config).unwrap());
        let image = crate::archive::from_config("gone:1".into(), &cfg, &config, vec![Layer { digest: layer.clone(), size, media_type: "application/vnd.oci.image.layer.v1.tar+gzip".into() }]);
        store.put_image(image.clone()).unwrap();
        let (host, served) = push_server();
        let target = Reference::parse(&format!("{host}/t:1")).unwrap();
        let removed = std::sync::atomic::AtomicBool::new(false);
        let pushed = test_client().push(&store, &image, &target, &|_| {
            if !removed.swap(true, std::sync::atomic::Ordering::SeqCst) {
                store.remove_image("gone:1").unwrap();
            }
        });
        quit(&host);
        let blobs = served.join().unwrap();
        pushed.unwrap();
        assert_eq!(blobs[&layer], b"\x1f\x8bnot really gzip");
        assert_eq!(blobs[&cfg], serde_json::to_vec(&config).unwrap());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A registry on loopback that takes pushes: every blob 404s on HEAD,
    /// uploads are one POST and one PUT. Returns the blobs and the manifest
    /// it got.
    /// Blobs by digest, and the manifest, as a push sent them.
    type Pushed = (HashMap<String, Vec<u8>>, Vec<u8>);

    fn push_server_with_manifest() -> (String, std::thread::JoinHandle<Pushed>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let served = std::thread::spawn(move || {
            let mut blobs = HashMap::new();
            let mut manifest = Vec::new();
            'conns: for c in listener.incoming() {
                let c = c.unwrap();
                // A TLS handshake on this plain-HTTP port is refused at once.
                let mut first = [0u8; 1];
                if c.peek(&mut first).unwrap_or(0) == 1 && first[0] == 0x16 {
                    let _ = std::io::Write::write_all(&mut &c, b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    continue;
                }
                let mut c = std::io::BufReader::new(c);
                loop {
                    let mut head = String::new();
                    let mut line = String::new();
                    while line != "\r\n" {
                        line.clear();
                        if std::io::BufRead::read_line(&mut c, &mut line).unwrap_or(0) == 0 {
                            continue 'conns;
                        }
                        head.push_str(&line);
                    }
                    let first = head.lines().next().unwrap_or_default().to_owned();
                    if first.starts_with("QUIT") {
                        break 'conns;
                    }
                    let len: usize = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|v| v.trim().parse().unwrap())).unwrap_or(0);
                    let mut body = vec![0u8; len];
                    c.read_exact(&mut body).unwrap();
                    let path = first.split(' ').nth(1).unwrap_or_default().to_owned();
                    // The scheme probe goes through another agent: its
                    // connection ends here, so the next one is served.
                    if first.starts_with("GET /v2/ ") {
                        let _ = c.get_mut().write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
                        continue 'conns;
                    }
                    let reply = if first.starts_with("HEAD") {
                        "HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n".to_owned()
                    } else if first.starts_with("POST") {
                        "HTTP/1.1 202 Accepted\r\nLocation: /v2/t/blobs/uploads/1\r\nConnection: close\r\nContent-Length: 0\r\n\r\n".to_owned()
                    } else if path.contains("/manifests/") {
                        manifest = body;
                        "HTTP/1.1 201 Created\r\nConnection: close\r\nContent-Length: 0\r\n\r\n".to_owned()
                    } else {
                        let digest = path.split("digest=").nth(1).unwrap_or_default().to_owned();
                        blobs.insert(digest, body);
                        "HTTP/1.1 201 Created\r\nConnection: close\r\nContent-Length: 0\r\n\r\n".to_owned()
                    };
                    c.get_mut().write_all(reply.as_bytes()).unwrap();
                }
            }
            (blobs, manifest)
        });
        (host, served)
    }

    /// A layer kept as a plain tar (built here) is pushed gzipped under the
    /// gzip media type, as BuildKit pushes it.
    #[test]
    fn push_sends_plain_tar_layers_gzipped() {
        let root = std::env::temp_dir().join(format!("asagiri-push-test-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        store.use_native_checks();
        let put = |bytes: &[u8]| {
            let mut w = store.ingest().unwrap();
            w.write_all(bytes).unwrap();
            w.finish().unwrap()
        };
        let tar: Vec<u8> = (0..20000).flat_map(|i| format!("line {i}\n").into_bytes()).chain(std::iter::repeat_n(0, 1024)).collect();
        let (layer, size) = put(&tar);
        let config = serde_json::json!({"os": "linux", "architecture": "amd64", "config": {}});
        let (cfg, _) = put(&serde_json::to_vec(&config).unwrap());
        let image = crate::archive::from_config("built:1".into(), &cfg, &config, vec![Layer { digest: layer.clone(), size, media_type: "application/vnd.oci.image.layer.v1.tar".into() }]);
        let (host, served) = push_server_with_manifest();
        let target = Reference::parse(&format!("{host}/t:1")).unwrap();
        test_client().push(&store, &image, &target, &|_| {}).unwrap();
        quit(&host);
        let (blobs, manifest) = served.join().unwrap();
        let manifest: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
        let l = &manifest["layers"][0];
        assert_eq!(l["mediaType"], "application/vnd.oci.image.layer.v1.tar+gzip");
        let sent = &blobs[l["digest"].as_str().unwrap()];
        assert_eq!(sha256_digest(sent), l["digest"].as_str().unwrap());
        assert_eq!(l["size"].as_u64().unwrap(), sent.len() as u64);
        assert_eq!(sent[..10], [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff]);
        assert!(sent.len() < tar.len() / 4);
        assert!(!blobs.contains_key(&layer), "the plain tar was pushed");
        assert_eq!(std::fs::read_dir(root.join("tmp")).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn blob() -> (Vec<u8>, String) {
        let data: Vec<u8> = (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let digest = sha256_digest(&data);
        (data, digest)
    }

    #[test]
    fn a_stalled_blob_resumes_where_it_stopped() {
        let (data, digest) = blob();
        let half = data.len() / 2;
        let body = data.clone();
        let (release, stalled) = std::sync::mpsc::channel();
        let stalled = std::sync::Mutex::new(Some(stalled));
        let (host, served) = blob_server(move |from, c| {
            if from == 0 {
                // Half the blob, then silence with the connection open.
                let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                let _ = c.write_all(&body[..half]);
                if let Some(receiver) = stalled.lock().unwrap().take() {
                    let _ = receiver.recv_timeout(Duration::from_secs(15));
                }
            } else {
                let rest = &body[from as usize..];
                let _ = write!(c, "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{}\r\n\r\n", rest.len(), body.len() - 1, body.len());
                let _ = c.write_all(rest);
            }
        });
        let root = std::env::temp_dir().join(format!("asagiri-stall-test-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let r = Reference::parse(&format!("{host}/test/blob:1")).unwrap();
        let got = test_client().download(&store, &r, &digest, &|_| {}).unwrap();
        assert_eq!(got, data.len() as u64);
        assert!(store.has_blob(&digest, data.len() as u64));
        release.send(()).expect("download must resume before the stalled response closes");
        quit(&host);
        assert_eq!(served.join().unwrap(), [0, half as u64]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_server_without_ranges_sends_the_blob_again() {
        let (data, digest) = blob();
        let body = data.clone();
        let tries = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (host, served) = blob_server(move |_, c| {
            let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
            // The first connection drops a third of the way in.
            if tries.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                let _ = c.write_all(&body[..body.len() / 3]);
                let _ = c.shutdown(std::net::Shutdown::Both);
            } else {
                let _ = c.write_all(&body);
            }
        });
        let root = std::env::temp_dir().join(format!("asagiri-norange-test-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let r = Reference::parse(&format!("{host}/test/blob:1")).unwrap();
        assert_eq!(test_client().download(&store, &r, &digest, &|_| {}).unwrap(), data.len() as u64);
        assert!(store.has_blob(&digest, data.len() as u64));
        quit(&host);
        let seen = served.join().unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0], 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A sink that keeps what it is given, and says when it was dropped.
    struct Kept {
        bytes: std::sync::Arc<Mutex<Vec<u8>>>,
        dropped: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }
    impl Write for Kept {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.bytes.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl LayerSink for Kept {
        fn finish(self: Box<Self>, _: &str) {}
    }
    impl Drop for Kept {
        fn drop(&mut self) {
            self.dropped.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// The unpack on the way gets every byte, once, in order, even when the
    /// download resumes part way (a `Range` request).
    #[test]
    fn a_tee_gets_the_whole_blob_across_a_resume() {
        let (data, digest) = blob();
        let half = data.len() / 2;
        let body = data.clone();
        let (host, served) = blob_server(move |from, c| {
            if from == 0 {
                let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                let _ = c.write_all(&body[..half]);
                let _ = c.shutdown(std::net::Shutdown::Both);
            } else {
                let rest = &body[from as usize..];
                let _ = write!(c, "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{}\r\n\r\n", rest.len(), body.len() - 1, body.len());
                let _ = c.write_all(rest);
            }
        });
        let root = std::env::temp_dir().join(format!("asagiri-tee-test-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let r = Reference::parse(&format!("{host}/test/blob:1")).unwrap();
        let (bytes, dropped) = (std::sync::Arc::new(Mutex::new(Vec::new())), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let mut sink: Option<Box<dyn LayerSink>> = Some(Box::new(Kept { bytes: bytes.clone(), dropped: dropped.clone() }));
        test_client().download_tee(&store, &r, &digest, u64::MAX, None, &|_| {}, &Cancel::new(), &mut sink).unwrap();
        assert!(sink.is_some(), "kept for its finish");
        assert_eq!(*bytes.lock().unwrap(), data);
        quit(&host);
        let _ = served.join();
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A blob that has to start over (no ranges) gives up its tee: it would
    /// otherwise get the first bytes twice.
    #[test]
    fn a_tee_is_dropped_when_the_blob_starts_over() {
        let (data, digest) = blob();
        let body = data.clone();
        let tries = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (host, served) = blob_server(move |_, c| {
            let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
            if tries.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                let _ = c.write_all(&body[..body.len() / 3]);
                let _ = c.shutdown(std::net::Shutdown::Both);
            } else {
                let _ = c.write_all(&body);
            }
        });
        let root = std::env::temp_dir().join(format!("asagiri-tee-over-test-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let r = Reference::parse(&format!("{host}/test/blob:1")).unwrap();
        let (bytes, dropped) = (std::sync::Arc::new(Mutex::new(Vec::new())), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let mut sink: Option<Box<dyn LayerSink>> = Some(Box::new(Kept { bytes, dropped: dropped.clone() }));
        assert_eq!(test_client().download_tee(&store, &r, &digest, u64::MAX, None, &|_| {}, &Cancel::new(), &mut sink).unwrap().0, data.len() as u64);
        assert!(sink.is_none() && dropped.load(std::sync::atomic::Ordering::SeqCst));
        assert!(store.has_blob(&digest, data.len() as u64), "the pull itself goes on");
        quit(&host);
        let _ = served.join();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_blob_that_never_arrives_gives_up() {
        let (_, digest) = blob();
        let (host, served) = blob_server(|_, c| {
            let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n");
            std::thread::sleep(Duration::from_millis(400));
        });
        let root = std::env::temp_dir().join(format!("asagiri-dead-test-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let r = Reference::parse(&format!("{host}/test/blob:1")).unwrap();
        assert!(test_client().download(&store, &r, &digest, &|_| {}).is_err());
        quit(&host);
        assert_eq!(served.join().unwrap().len(), BLOB_TRIES as usize);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_cancellable_download_keeps_its_read_budget_for_slow_data() {
        let (data, digest) = blob();
        let body = data.clone();
        let (host, served) = blob_server(move |_, c| {
            // Both response headers and body data may take longer than a
            // cancellation poll. Neither is a stall within the 2 s budget.
            std::thread::sleep(Duration::from_millis(400));
            let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
            let _ = c.write_all(&body[..body.len() / 2]);
            std::thread::sleep(Duration::from_millis(400));
            let _ = c.write_all(&body[body.len() / 2..]);
        });
        let root = std::env::temp_dir().join(format!("asagiri-slow-cancel-test-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let reference = Reference::parse(&format!("{host}/test/blob:1")).unwrap();
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .tls_config(crate::tls_config(&crate::roots::trusted()))
            .build();
        let agent = ureq::Agent::with_parts(config, crate::connect::connector_with(Duration::from_secs(2)), ureq::unversioned::resolver::DefaultResolver::default());
        let client = Client { agent, ..Client::new() };
        let cancel = Cancel::new();
        let result = {
            let _on = cancel.enter();
            client.download_with(&store, &reference, &digest, u64::MAX, None, &|_| {}, &cancel)
        };
        quit(&host);
        let requests = served.join().unwrap();
        let saved = store.has_blob(&digest, data.len() as u64);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(result.unwrap().0, data.len() as u64);
        assert!(saved);
        assert_eq!(requests, [0], "slow data must not start a retry");
    }

    #[test]
    fn a_cancelled_download_stops_at_once_and_leaves_nothing() {
        let (data, digest) = blob();
        let body = data.clone();
        let (host, served) = blob_server(move |_, c| {
            // Half the blob, then silence with the connection open.
            let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
            let _ = c.write_all(&body[..body.len() / 2]);
            std::thread::sleep(Duration::from_secs(5));
        });
        let root = std::env::temp_dir().join(format!("asagiri-cancel-test-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let r = Reference::parse(&format!("{host}/test/blob:1")).unwrap();
        // Stalls only give up after 10 s: the cancel must not wait for that.
        let cfg = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .tls_config(crate::tls_config(&crate::roots::trusted()))
            .build();
        let agent = ureq::Agent::with_parts(cfg, crate::connect::connector_with(Duration::from_secs(10)), ureq::unversioned::resolver::DefaultResolver::default());
        let client = Client { agent, ..Client::new() };
        let cancel = Cancel::new();
        let c = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            c.cancel();
        });
        let started = Instant::now();
        let result = {
            let _on = cancel.enter();
            client.download_with(&store, &r, &digest, u64::MAX, None, &|_| {}, &cancel)
        };
        assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
        assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
        assert!(!store.has_blob(&digest, data.len() as u64));
        assert_eq!(std::fs::read_dir(root.join("tmp")).unwrap().count(), 0, "the partial blob is removed");
        quit(&host);
        assert_eq!(served.join().unwrap(), [0]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_cancellable_download_allows_slow_headers_and_body_without_retry() {
        let (data, digest) = blob();
        let body = data.clone();
        let (host, served) = blob_server(move |_, c| {
            std::thread::sleep(Duration::from_millis(400));
            let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            std::thread::sleep(Duration::from_millis(400));
            let _ = c.write_all(&body);
        });
        let root = std::env::temp_dir().join(format!("asagiri-slow-pull-{}-{}", std::process::id(), host.replace(':', "-")));
        assert!(!root.exists());
        let store = Store::open(&root).unwrap();
        let r = Reference::parse(&format!("{host}/test/blob:1")).unwrap();
        let cfg = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(2))).build();
        let agent = ureq::Agent::with_parts(cfg, crate::connect::connector_with(Duration::from_secs(2)), ureq::unversioned::resolver::DefaultResolver::default());
        let client = Client { agent, ..Client::new() };
        let cancel = Cancel::new();
        let result = {
            let _on = cancel.enter();
            client.download_with(&store, &r, &digest, u64::MAX, None, &|_| {}, &cancel)
        };
        quit(&host);
        let requests = served.join().unwrap();
        let complete = store.has_blob(&digest, data.len() as u64);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(result.unwrap().0, data.len() as u64);
        assert!(complete, "the entire blob passed digest validation");
        assert_eq!(requests, [0], "a poll must not turn an ordinary slow response into a retry");
    }

    #[test]
    fn the_next_page_of_tags_comes_from_the_link_header() {
        assert_eq!(next_link(r#"</v2/o/r/tags/list?last=1.9&n=1000>; rel="next""#), Some("/v2/o/r/tags/list?last=1.9&n=1000"));
        assert_eq!(next_link(r#"<https://elsewhere.example/x>; rel="prev""#), None);
    }

    #[test]
    fn registry_tags_are_newest_version_first() {
        let mut tags = ["1.9", "1.10", "1.2-rc1", "latest", "1.2", "1.2.1", "main"].map(String::from).to_vec();
        tags.sort_by(|a, b| version_order(b, a));
        assert_eq!(tags, ["1.10", "1.9", "1.2.1", "1.2", "1.2-rc1", "main", "latest"]);
    }

    #[test]
    fn transient_failures_are_the_network_and_5xx() {
        assert!(transient(&Error::Io(io::Error::other(ureq::Error::Timeout(ureq::Timeout::RecvBody)))));
        assert!(transient(&Error::Io(io::ErrorKind::ConnectionReset.into())));
        assert!(transient(&Error::Status { url: String::new(), status: 503, body: String::new() }));
        assert!(!transient(&Error::Status { url: String::new(), status: 404, body: String::new() }));
        assert!(!transient(&Error::Io(io::Error::new(io::ErrorKind::InvalidData, "digest mismatch"))));
        assert!(!transient(&Error::Io(io::Error::other(ureq::Error::BodyExceedsLimit(10)))));
    }

    #[test]
    fn mirrors_are_tried_in_order_and_only_for_docker_hub() {
        let hub = Reference::parse("nginx:1.27").unwrap();
        let client = Client::new().with_mirrors(vec![
            Mirror::parse("mirror.example.com").unwrap(),
            Mirror::parse("mirror.example.net/docker.io").unwrap(),
        ]);
        let targets = client.targets(&hub);
        let hosts: Vec<&str> = targets.iter().map(|r| r.registry.as_str()).collect();
        assert_eq!(hosts, ["mirror.example.com", "mirror.example.net", "docker.io"]);
        assert_eq!(targets[1].repository, "docker.io/library/nginx");
        assert_eq!(targets[2].repository, "library/nginx");
        assert_eq!(targets[2].reference, "1.27");

        let ghcr = Reference::parse("ghcr.io/o/r:v1").unwrap();
        assert_eq!(client.targets(&ghcr), vec![ghcr.clone()]);
    }

    #[test]
    fn a_mirror_serves_the_image_under_the_original_name() {
        let (mirror, mirror_seen) = image_server(200);
        let (origin, origin_seen) = image_server(200);
        let root = std::env::temp_dir().join(format!("asagiri-mirror-hit-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let name = Reference::parse("alpine:3.22").unwrap();
        let targets = vec![name.via(&mirror, None), name.via(&origin, None)];
        let platform = Platform { os: "linux".into(), architecture: "amd64".into(), variant: None };
        let image = test_client().pull_from(&store, &name, &targets, &platform, &|_| {}, &Cancel::new()).unwrap();
        assert_eq!(image.name, "alpine:3.22", "the mirror's name never shows");
        assert_eq!(image.layers.len(), 1);
        let path = store.blob_path(&image.digest).unwrap();
        let manifest = std::fs::read(&path).unwrap();
        std::fs::write(&path, vec![0; manifest.len()]).unwrap();
        test_client().pull_from(&store, &name, &targets, &platform, &|_| {}, &Cancel::new()).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), manifest, "re-pull repairs same-length manifest corruption");
        quit(&mirror);
        quit(&origin);
        assert!(mirror_seen.join().unwrap().iter().any(|p| p.contains("/manifests/")));
        assert!(origin_seen.join().unwrap().is_empty(), "the origin is not asked when the mirror has it");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_mirror_gets_no_origin_credentials_for_manifests_or_blobs() {
        let (mirror, seen) = image_server(200);
        let root = std::env::temp_dir().join(format!("asagiri-mirror-auth-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let name = Reference::parse("alpine:3.22").unwrap();
        let platform = Platform { os: "linux".into(), architecture: "amd64".into(), variant: None };
        let client = test_client().with_credentials(Some(Credentials {
            registry_token: "origin-only-test-token".into(), ..Default::default()
        }));
        let result = client.pull_from(&store, &name, &[name.via(&mirror, None)], &platform, &|_| {}, &Cancel::new());
        quit(&mirror);
        let requests = seen.join().unwrap();
        result.unwrap();
        assert!(requests.iter().any(|r| r.contains("/manifests/")));
        assert_eq!(requests.iter().filter(|r| r.contains("/blobs/")).count(), 2, "config and layer were both requested");
        assert!(requests.iter().all(|r| !r.ends_with("(with credentials)")), "the mirror received credentials: {requests:?}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_mirror_without_the_image_falls_back_to_the_registry() {
        let (mirror, mirror_seen) = image_server(404);
        let (origin, origin_seen) = image_server(200);
        let root = std::env::temp_dir().join(format!("asagiri-mirror-miss-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let name = Reference::parse("alpine:3.22").unwrap();
        let targets = vec![name.via(&mirror, None), name.via(&origin, None)];
        let platform = Platform { os: "linux".into(), architecture: "amd64".into(), variant: None };
        let image = test_client().pull_from(&store, &name, &targets, &platform, &|_| {}, &Cancel::new()).unwrap();
        assert_eq!(image.name, "alpine:3.22");
        quit(&mirror);
        quit(&origin);
        assert!(mirror_seen.join().unwrap().iter().any(|p| p.contains("/manifests/")));
        assert!(origin_seen.join().unwrap().iter().any(|p| p.contains("/manifests/")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_cancelled_pull_does_not_try_the_next_registry() {
        let (mirror, mirror_seen) = image_server(200);
        let (origin, origin_seen) = image_server(200);
        let root = std::env::temp_dir().join(format!("asagiri-mirror-cancel-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let name = Reference::parse("alpine:3.22").unwrap();
        let targets = vec![name.via(&mirror, None), name.via(&origin, None)];
        let platform = Platform { os: "linux".into(), architecture: "amd64".into(), variant: None };
        let cancel = Cancel::new();
        cancel.cancel();
        let result = test_client().pull_from(&store, &name, &targets, &platform, &|_| {}, &cancel);
        assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
        quit(&mirror);
        quit(&origin);
        assert!(mirror_seen.join().unwrap().is_empty());
        assert!(origin_seen.join().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fetching_leaves_the_image_index_unchanged_until_recorded() {
        let (mirror, seen) = image_server(200);
        let root = std::env::temp_dir().join(format!("asagiri-fetch-record-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let name = Reference::parse("fetch-record:latest").unwrap();
        let platform = Platform { os: "linux".into(), architecture: "amd64".into(), variant: None };
        let client = test_client().with_mirrors(vec![Mirror::parse(&format!("http://{mirror}")).unwrap()]);
        let image = client.fetch_with(&store, &name, &platform, &|_| {}, &Cancel::new()).unwrap();
        assert!(store.images().unwrap().is_empty());
        assert!(store.read_config(&image.config_digest).is_ok());
        assert!(image.layers.iter().all(|layer| store.has_blob(&layer.digest, layer.size)));

        let previous = Image { pulled_at: 1, ..image.clone() };
        store.put_image(previous).unwrap();
        client.fetch_with(&store, &name, &platform, &|_| {}, &Cancel::new()).unwrap();
        assert_eq!(store.find(&name.short()).unwrap().unwrap().pulled_at, 1);

        // Raw pulls and the builder still deliberately record their downloads.
        let pulled = client.pull_with(&store, &name, &platform, &|_| {}, &Cancel::new()).unwrap();
        assert_eq!(store.find(&name.short()).unwrap().unwrap().pulled_at, pulled.pulled_at);
        assert_ne!(pulled.pulled_at, 1);
        quit(&mirror);
        assert!(!seen.join().unwrap().is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A server on loopback that records each request's head and answers it
    /// with `reply(head)`, over plain HTTP.
    fn recording_server(reply: impl Fn(&str) -> String + Send + Sync + 'static) -> (String, std::sync::Arc<Mutex<Vec<String>>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let host = format!("127.0.0.1:{}", listener.local_addr().unwrap().port());
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let reply = std::sync::Arc::new(reply);
        std::thread::spawn(move || {
            for sock in listener.incoming().flatten() {
                let (log, reply) = (log.clone(), reply.clone());
                std::thread::spawn(move || {
                    let mut sock = sock;
                    let _ = sock.set_read_timeout(Some(Duration::from_secs(10)));
                    let mut head = Vec::new();
                    let mut b = [0u8; 1];
                    while !head.ends_with(b"\r\n\r\n") && sock.read(&mut b).unwrap_or(0) == 1 {
                        head.push(b[0]);
                    }
                    let head = String::from_utf8_lossy(&head).to_string();
                    if head.is_empty() {
                        return;
                    }
                    log.lock().unwrap().push(head.clone());
                    let _ = sock.write_all(reply(&head).as_bytes());
                    let _ = sock.flush();
                });
            }
        });
        (host, seen)
    }

    fn pull_through(mirror: &str, origin: &str, tag: &str) -> (Result<Image, Error>, Vec<Progress>) {
        let root = std::env::temp_dir().join(format!("asagiri-mirror-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = Store::open(&root).unwrap();
        let name = Reference::parse("alpine:3.22").unwrap();
        let targets = vec![name.via(mirror, None), name.via(origin, None)];
        let platform = Platform { os: "linux".into(), architecture: "amd64".into(), variant: None };
        let said = Mutex::new(Vec::new());
        let result = test_client().pull_from(&store, &name, &targets, &platform, &|p| said.lock().unwrap().push(p), &Cancel::new());
        let _ = std::fs::remove_dir_all(&root);
        (result, said.into_inner().unwrap())
    }

    /// A mirror whose manifest resolves but whose layer is missing, or
    /// whose image is for another platform than its index says: the pull
    /// moves on to the next, and the image is the next one's.
    #[test]
    fn a_mirror_that_fails_after_the_manifest_hands_the_pull_on() {
        for (tag, mirror) in [("blob", image_server_with(200, "amd64", None)), ("arch", image_server_with(200, "arm64", Some(b"asagiri registry mirror test layer".to_vec())))] {
            let (mirror, mirror_seen) = mirror;
            let (origin, origin_seen) = image_server(200);
            let (image, said) = pull_through(&mirror, &origin, tag);
            let image = image.unwrap();
            // The stand-in for Docker Hub here is a loopback server too, so
            // the image names it as where it came from.
            assert_eq!(image.mirror.as_deref(), Some(origin.as_str()), "{tag}: the image is the next one's: {said:?}");
            assert!(said.iter().any(|p| matches!(p, Progress::MirrorFallback { .. })), "{tag}");
            if tag == "arch" {
                // Passed over before any layer: none of its layers is shown.
                let fallback = said.iter().position(|p| matches!(p, Progress::MirrorFallback { .. })).unwrap();
                assert!(!said[..fallback].iter().any(|p| matches!(p, Progress::Resolved { .. } | Progress::Layer { .. })), "{said:?}");
            }
            quit(&mirror);
            quit(&origin);
            assert!(mirror_seen.join().unwrap().iter().any(|p| p.contains("/manifests/")), "{tag}");
            assert!(origin_seen.join().unwrap().iter().any(|p| p.contains("/blobs/")), "{tag}");
        }
    }

    /// An image a mirror served says so: in the image, and as the pull goes.
    #[test]
    fn an_image_from_a_mirror_records_the_mirror() {
        let (mirror, _) = image_server(200);
        let (origin, _) = image_server(200);
        let (image, said) = pull_through(&mirror, &origin, "record");
        assert_eq!(image.unwrap().mirror.as_deref(), Some(mirror.as_str()));
        assert!(said.iter().any(|p| matches!(p, Progress::FromMirror { mirror: m } if *m == mirror)));
        quit(&mirror);
        quit(&origin);
    }

    /// A layer longer than its manifest says is refused, not written out.
    #[test]
    fn a_layer_longer_than_the_manifest_says_is_refused() {
        let mut long = b"asagiri registry mirror test layer".to_vec();
        long.extend_from_slice(&[b'x'; 4096]);
        let (origin, _) = image_server_with(200, "amd64", Some(long));
        let root = std::env::temp_dir().join(format!("asagiri-long-layer-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let name = Reference::parse(&format!("{origin}/team/app:1")).unwrap();
        let platform = Platform { os: "linux".into(), architecture: "amd64".into(), variant: None };
        assert!(test_client().pull(&store, &name, &platform, &|_| {}).is_err());
        assert_eq!(std::fs::read_dir(root.join("tmp")).map(|d| d.count()).unwrap_or(0), 0, "nothing is left of it");
        quit(&origin);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A layer longer than its manifest says, whose digest is the longer
    /// body's, is refused before it goes into the store, whatever limit the
    /// read had (here none, and no length header).
    #[test]
    fn a_layer_of_the_wrong_length_never_reaches_the_store() {
        let body = "asagiri registry test layer, one byte longer than declared";
        let (host, _) = recording_server(move |_| format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{body}\r\n0\r\n\r\n", body.len()));
        let root = std::env::temp_dir().join(format!("asagiri-wrong-length-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = Store::open(&root).unwrap();
        let r = Reference::parse(&format!("{host}/team/app:1")).unwrap();
        let digest = sha256_digest(body.as_bytes());
        let declared = body.len() as u64 - 1;
        let got = test_client().download_with(&store, &r, &digest, u64::MAX, Some(declared), &|_| {}, &Cancel::new());
        assert!(got.is_err(), "{got:?}");
        assert!(!store.blob_path(&digest).unwrap().exists(), "the blob was not stored");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A blob with a declared size is read no further than one byte past
    /// it, whatever larger limit the caller gave (a config's is MAX_CONFIG).
    #[test]
    fn a_blob_is_read_no_further_than_its_declared_size() {
        let body = "x".repeat(64 * 1024);
        let sent = body.clone();
        let (host, _) = recording_server(move |_| format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{sent}\r\n0\r\n\r\n", sent.len()));
        let root = std::env::temp_dir().join(format!("asagiri-declared-size-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = Store::open(&root).unwrap();
        let r = Reference::parse(&format!("{host}/team/app:1")).unwrap();
        let digest = sha256_digest(body.as_bytes());
        let got = test_client().download_with(&store, &r, &digest, crate::store::MAX_CONFIG, Some(100), &|_| {}, &Cancel::new());
        let err = format!("{got:?}");
        assert!(err.contains("BodyExceedsLimit(101)"), "{err}");
        assert!(!store.blob_path(&digest).unwrap().exists(), "the blob was not stored");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A mirror's image for another platform is turned down from its config,
    /// before any of its layers is fetched.
    #[test]
    fn a_mirror_for_another_platform_is_left_before_its_layers() {
        let (mirror, mirror_seen) = image_server_with(200, "arm64", Some(b"asagiri registry mirror test layer".to_vec()));
        let (origin, _) = image_server(200);
        let (image, _) = pull_through(&mirror, &origin, "platform-first");
        assert!(image.is_ok());
        quit(&mirror);
        quit(&origin);
        let layer = sha256_digest(b"asagiri registry mirror test layer");
        let asked = mirror_seen.join().unwrap();
        assert!(!asked.iter().any(|p| p.contains(&layer)), "{asked:?}");
    }

    /// Signed in to Docker Hub, a pull asks the mirrors only for official
    /// images: any other repository may be private.
    #[test]
    fn a_signed_in_pull_keeps_its_own_repositories_off_the_mirrors() {
        let client = Client::new().with_mirrors(vec![Mirror::parse("mirror.example.com").unwrap()]);
        let signed_in = Client::new().with_mirrors(vec![Mirror::parse("mirror.example.com").unwrap()]).with_credentials(me());
        let official = Reference::parse("alpine:3.22").unwrap();
        let own = Reference::parse("someone/private:1").unwrap();
        assert_eq!(client.targets(&own).len(), 2, "anonymous: the mirror, then Hub");
        assert_eq!(signed_in.targets(&official).len(), 2);
        assert_eq!(signed_in.targets(&own), vec![own.clone()], "signed in: Hub only");
    }

    #[test]
    fn a_mirrors_answer_is_printed_without_its_control_characters() {
        assert_eq!(printable("no\x1b[31m red\r\nhere"), "no [31m red  here");
        let long = "x".repeat(500);
        assert_eq!(printable(&long).chars().count(), 201);
    }

    #[test]
    fn a_mirror_is_never_sent_the_docker_hub_sign_in() {
        let (mirror, mirror_seen) = image_server(200);
        let root = std::env::temp_dir().join(format!("asagiri-mirror-creds-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let name = Reference::parse("alpine:3.22").unwrap();
        let targets = vec![name.via(&mirror, None), name.clone()];
        let platform = Platform { os: "linux".into(), architecture: "amd64".into(), variant: None };
        let signed_in = test_client().with_credentials(Some(Credentials { username: "alice".into(), password: "hub-password".into(), registry_token: "hub-token".into(), ..Default::default() }));
        let image = signed_in.pull_from(&store, &name, &targets, &platform, &|_| {}, &Cancel::new()).unwrap();
        assert_eq!(image.name, "alpine:3.22");
        quit(&mirror);
        let seen = mirror_seen.join().unwrap();
        assert!(seen.iter().any(|p| p.contains("/blobs/")), "the layers came from the mirror: {seen:?}");
        let sent: Vec<&String> = seen.iter().filter(|p| p.ends_with("(with credentials)")).collect();
        assert!(sent.is_empty(), "the mirror was sent the Docker Hub sign-in: {sent:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A mirror that wants a token, asked by a client signed in to Docker
    /// Hub: its challenge is answered anonymously, and nothing of the Hub
    /// sign-in reaches it, the token request included.
    #[test]
    fn a_mirrors_token_challenge_is_answered_without_the_hub_sign_in() {
        let me_host: Arc<std::sync::OnceLock<String>> = Arc::default();
        let at = me_host.clone();
        let (mirror, seen) = recording_server(move |head| {
            let lower = head.to_ascii_lowercase();
            if head.starts_with("GET /token") {
                "HTTP/1.1 200 OK\r\nContent-Length: 15\r\nConnection: close\r\n\r\n{\"token\":\"mt\"}".into()
            } else if lower.contains("authorization: bearer mt") {
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into()
            } else {
                format!("HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Bearer realm=\"http://{}/token\",service=\"m\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", at.get().unwrap())
            }
        });
        me_host.set(mirror.clone()).unwrap();
        let root = std::env::temp_dir().join(format!("asagiri-mirror-401-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let name = Reference::parse("alpine:3.22").unwrap();
        let platform = Platform { os: "linux".into(), architecture: "amd64".into(), variant: None };
        let signed_in = test_client().with_credentials(Some(Credentials { username: "alice".into(), password: "hub-password".into(), registry_token: "hub-token".into(), ..Default::default() }));
        assert!(signed_in.pull_from(&store, &name, &[name.via(&mirror, None)], &platform, &|_| {}, &Cancel::new()).is_err());
        let heads = seen.lock().unwrap().join("\n").to_ascii_lowercase();
        assert!(heads.contains("get /token"), "the mirror's challenge was answered: {heads}");
        let token_request = heads.split("\r\n\r\n").find(|h| h.contains("get /token")).unwrap_or_default().to_owned();
        assert!(!token_request.contains("authorization"), "{token_request}");
        assert!(!heads.contains("basic ") && !heads.contains("hub-token") && !heads.contains("alice"), "{heads}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A tar of a few files, the `stargz.index.json` entry eStargz carries
    /// when `toc` is set.
    fn fixture_tar(toc: bool) -> Vec<u8> {
        let mut t = tar::Builder::new(Vec::new());
        let mut files: Vec<(&str, Vec<u8>)> = vec![("etc/a", vec![b'a'; 3000]), ("etc/b", (0..70_000u32).map(|i| (i * 31 % 253) as u8).collect()), ("c", b"c".to_vec())];
        if toc {
            files.push(("stargz.index.json", br#"{"version":1,"entries":[]}"#.to_vec()));
        }
        for (name, body) in files {
            let mut h = tar::Header::new_ustar();
            h.set_size(body.len() as u64);
            h.set_mode(0o644);
            t.append_data(&mut h, name, &body[..]).unwrap();
        }
        t.into_inner().unwrap()
    }

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        use std::io::Write as _;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(bytes).unwrap();
        gz.finish().unwrap()
    }

    fn zstd(bytes: &[u8]) -> Vec<u8> {
        ruzstd::encoding::compress_to_vec(bytes, ruzstd::encoding::CompressionLevel::Fastest)
    }

    /// A zstd skippable frame holding `payload`.
    fn skippable(magic: u32, payload: &[u8]) -> Vec<u8> {
        let mut f = magic.to_le_bytes().to_vec();
        f.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        f.extend_from_slice(payload);
        f
    }

    /// The layer blobs real registries serve, each with its media type and
    /// the tar it unpacks to.
    fn layer_kinds() -> Vec<(&'static str, &'static str, Vec<u8>, Vec<u8>)> {
        let tar = fixture_tar(false);
        let mut kinds = Vec::new();
        kinds.push(("gzip", "application/vnd.oci.image.layer.v1.tar+gzip", gzip(&tar), tar.clone()));
        kinds.push(("docker gzip", "application/vnd.docker.image.rootfs.diff.tar.gzip", gzip(&tar), tar.clone()));
        kinds.push(("zstd", "application/vnd.oci.image.layer.v1.tar+zstd", zstd(&tar), tar.clone()));
        // Several frames, as `zstd -T0`, pzstd and zstd:chunked write.
        let mut frames = Vec::new();
        for part in tar.chunks(5000) {
            frames.extend(zstd(part));
        }
        kinds.push(("zstd, several frames", "application/vnd.oci.image.layer.v1.tar+zstd", frames.clone(), tar.clone()));
        // zstd:chunked: one frame per stretch of the tar, then the TOC and
        // the tar-split data in skippable frames, then the footer in one.
        let mut chunked = frames;
        chunked.extend(skippable(0x184D_2A50, &zstd(br#"{"version":1,"entries":[]}"#)));
        chunked.extend(skippable(0x184D_2A50, &zstd(b"tar-split data")));
        let mut footer = vec![0u8; 56];
        footer.extend_from_slice(b"GNUlInUx");
        chunked.extend(skippable(0x184D_2A50, &footer));
        kinds.push(("zstd:chunked", "application/vnd.oci.image.layer.v1.tar+zstd", chunked, tar.clone()));
        // A skippable frame first, too.
        let mut lead = skippable(0x184D_2A5F, b"before");
        lead.extend(zstd(&tar));
        kinds.push(("zstd, skippable frame first", "application/vnd.oci.image.layer.v1.tar+zstd", lead, tar.clone()));
        // eStargz: gzip members (one per stretch), the TOC entry in the tar,
        // and a footer member with an extra field and nothing inside.
        let stargz_tar = fixture_tar(true);
        let mut stargz = Vec::new();
        for part in stargz_tar.chunks(4096) {
            stargz.extend(gzip(part));
        }
        let mut footer = flate2::GzBuilder::new().extra(format!("{:016x}STARGZ", stargz.len()).into_bytes()).write(Vec::new(), flate2::Compression::default());
        std::io::Write::flush(&mut footer).unwrap();
        stargz.extend(footer.finish().unwrap());
        kinds.push(("eStargz", "application/vnd.oci.image.layer.v1.tar+gzip", stargz, stargz_tar));
        kinds.push(("uncompressed", "application/vnd.oci.image.layer.v1.tar", tar.clone(), tar.clone()));
        kinds.push(("docker uncompressed", "application/vnd.docker.image.rootfs.diff.tar", tar.clone(), tar.clone()));
        kinds.push(("foreign", "application/vnd.docker.image.rootfs.foreign.diff.tar.gzip", gzip(&tar), tar.clone()));
        kinds.push(("non-distributable", "application/vnd.oci.image.layer.nondistributable.v1.tar+gzip", gzip(&tar), tar));
        kinds
    }

    /// A registry of one image of `layers` (media type, blob), its config
    /// naming `diff_ids`; behind an index with an attestation manifest
    /// beside it when `index` is set. Foreign layers carry `urls`.
    fn image_registry(layers: &[(&str, Vec<u8>)], diff_ids: &[String], index: bool) -> PathServer {
        let config = serde_json::to_vec(&serde_json::json!({"architecture": "amd64", "os": "linux", "rootfs": {"type": "layers", "diff_ids": diff_ids}})).unwrap();
        let cfg_digest = sha256_digest(&config);
        let descs: Vec<serde_json::Value> = layers
            .iter()
            .map(|(mt, b)| {
                let mut d = serde_json::json!({"mediaType": mt, "digest": sha256_digest(b), "size": b.len()});
                if mt.contains("foreign") || mt.contains("nondistributable") {
                    d["urls"] = serde_json::json!(["https://example.invalid/layer"]);
                }
                d
            })
            .collect();
        let manifest = serde_json::to_vec(&serde_json::json!({"schemaVersion": 2, "mediaType": "application/vnd.docker.distribution.manifest.v2+json",
            "config": {"mediaType": "application/vnd.docker.container.image.v1+json", "digest": cfg_digest, "size": config.len()},
            "layers": descs})).unwrap();
        let m_digest = sha256_digest(&manifest);
        let att = serde_json::to_vec(&serde_json::json!({"schemaVersion": 2, "mediaType": OCI_MANIFEST,
            "config": {"mediaType": "application/vnd.oci.image.config.v1+json", "digest": sha256_digest(b"{}"), "size": 2},
            "layers": [{"mediaType": "application/vnd.in-toto+json", "digest": sha256_digest(b"att"), "size": 3}]})).unwrap();
        let att_digest = sha256_digest(&att);
        let idx = serde_json::to_vec(&serde_json::json!({"schemaVersion": 2, "mediaType": "application/vnd.oci.image.index.v1+json", "manifests": [
            {"mediaType": OCI_MANIFEST, "digest": att_digest, "size": att.len(), "platform": {"architecture": "unknown", "os": "unknown"},
             "annotations": {"vnd.docker.reference.digest": m_digest, "vnd.docker.reference.type": "attestation-manifest"}},
            {"mediaType": "application/vnd.docker.distribution.manifest.v2+json", "digest": m_digest, "size": manifest.len(), "platform": {"architecture": "amd64", "os": "linux"}}]})).unwrap();
        let mut blobs: Vec<(String, Vec<u8>)> = layers.iter().map(|(_, b)| (sha256_digest(b), b.clone())).collect();
        blobs.push((cfg_digest, config));
        path_server(move |path| {
            if path.contains("/manifests/") {
                if path.ends_with(&m_digest) || !index {
                    return (200, "application/vnd.docker.distribution.manifest.v2+json", manifest.clone());
                }
                if path.ends_with(&att_digest) {
                    return (200, OCI_MANIFEST, att.clone());
                }
                return (200, "application/vnd.oci.image.index.v1+json", idx.clone());
            }
            match blobs.iter().find(|(d, _)| path.ends_with(d.as_str())) {
                Some((_, b)) => (200, "application/octet-stream", b.clone()),
                None => (404, "application/json", b"{}".to_vec()),
            }
        })
    }

    /// Every kind of layer a registry serves pulls, alone, after a layer of
    /// another kind, and behind an index with an attestation manifest; a
    /// config naming another number of layers than the manifest is refused.
    #[test]
    fn a_pull_takes_every_kind_of_layer_and_refuses_a_wrong_layer_count() {
        let root = std::env::temp_dir().join(format!("asagiri-layer-kinds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let platform = Platform { os: "linux".into(), architecture: "amd64".into(), variant: None };
        let base = fixture_tar(false)[..512].to_vec();
        let (base_blob, base_tar) = (gzip(&base), base);
        for (n, (kind, mt, blob, tar)) in layer_kinds().into_iter().enumerate() {
            for index in [false, true] {
                let store = Store::open(root.join(format!("{n}-{index}"))).unwrap();
                store.use_native_checks();
                let layers = [("application/vnd.oci.image.layer.v1.tar+gzip", base_blob.clone()), (mt, blob.clone())];
                let good = [sha256_digest(&base_tar), sha256_digest(&tar)];
                let server = image_registry(&layers, &good, index);
                let r = Reference::parse(&format!("{}/kind:1", server.host)).unwrap();
                let image = test_client().pull(&store, &r, &platform, &|_| {}).unwrap_or_else(|e| panic!("{kind} (index {index}): {e}"));
                assert_eq!(image.layers.len(), 2, "{kind}");
                assert!(store.has_blob(&sha256_digest(&blob), blob.len() as u64), "{kind}");
                // The tar the blob holds is the one its config names.
                let mut out = Vec::new();
                if mt.ends_with("zstd") {
                    crate::compress::ZstdFrames::new(&blob[..]).read_to_end(&mut out).unwrap();
                } else if mt.ends_with("gzip") {
                    flate2::read::MultiGzDecoder::new(&blob[..]).read_to_end(&mut out).unwrap();
                } else {
                    out.clone_from(&blob);
                }
                assert_eq!(sha256_digest(&out), good[1], "{kind}");

                // A config that names fewer layers than the manifest.
                let store = Store::open(root.join(format!("{n}-{index}-count"))).unwrap();
                store.use_native_checks();
                let server = image_registry(&layers, &good[..1], index);
                let r = Reference::parse(&format!("{}/kind:3", server.host)).unwrap();
                let err = test_client().pull(&store, &r, &platform, &|_| {}).expect_err(kind);
                assert!(err.to_string().contains("lists 1 layers, the image has 2"), "{kind}: {err}");
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    fn me() -> Option<Credentials> {
        Some(Credentials { username: "me".into(), password: "secret".into(), ..Default::default() })
    }

    /// A registry that serves one image under any repository name: an index
    /// with one linux/amd64 manifest, its config and one layer.
    /// `manifest_status` answers a manifest request instead of the image
    /// when it is not 200, for a mirror that does not have it.
    fn image_server(manifest_status: u16) -> (String, std::thread::JoinHandle<Vec<String>>) {
        image_server_with(manifest_status, "amd64", Some(b"asagiri registry mirror test layer".to_vec()))
    }

    /// [`image_server`] serving its image for `arch`, and `layer` as the
    /// layer's bytes: `None` answers 404 for it (a mirror missing a blob).
    fn image_server_with(manifest_status: u16, arch: &str, layer: Option<Vec<u8>>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let expected: Vec<u8> = b"asagiri registry mirror test layer".to_vec();
        let layer_digest = sha256_digest(&expected);
        let layer_bytes = layer;
        let config: Vec<u8> = format!(r#"{{"architecture":"{arch}","os":"linux","config":{{}},"rootfs":{{"type":"layers","diff_ids":["{layer_digest}"]}}}}"#).into_bytes();
        let config_digest = sha256_digest(&config);
        let manifest = serde_json::json!({
            "schemaVersion": 2,
            "mediaType": "application/vnd.docker.distribution.manifest.v2+json",
            "config": {"mediaType": "application/vnd.docker.container.image.v1+json", "size": config.len(), "digest": config_digest},
            "layers": [{"mediaType": "application/vnd.docker.image.rootfs.diff.tar.gzip", "size": expected.len(), "digest": layer_digest}],
        })
        .to_string();
        let manifest_digest = sha256_digest(manifest.as_bytes());
        let index = serde_json::json!({
            "schemaVersion": 2,
            "mediaType": "application/vnd.docker.distribution.manifest.list.v2+json",
            "manifests": [{
                "mediaType": "application/vnd.docker.distribution.manifest.v2+json",
                "size": manifest.len(),
                "digest": manifest_digest,
                "platform": {"architecture": "amd64", "os": "linux"},
            }],
        })
        .to_string();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let host = format!("127.0.0.1:{}", listener.local_addr().unwrap().port());
        let served = std::thread::spawn(move || {
            let mut seen = Vec::new();
            listener.set_nonblocking(true).unwrap();
            let end = Instant::now() + Duration::from_secs(20);
            while Instant::now() < end {
                let Ok((mut c, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                };
                c.set_nonblocking(false).unwrap();
                // A TLS handshake on this plain-HTTP port is refused at once,
                // as Go's and nginx's servers refuse it.
                let mut first = [0u8; 1];
                if c.peek(&mut first).unwrap_or(0) == 1 && first[0] == 0x16 {
                    let _ = c.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    continue;
                }
                let mut head = Vec::new();
                let mut b = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && c.read(&mut b).unwrap_or(0) == 1 {
                    head.push(b[0]);
                }
                let head = String::from_utf8_lossy(&head).to_string();
                if head.is_empty() {
                    break;
                }
                if head.starts_with("QUIT") {
                    break;
                }
                let path = head.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("").to_string();
                // A request that carried credentials is marked, so a test can
                // tell what a mirror was sent.
                let authed = head.to_ascii_lowercase().contains("\nauthorization:");
                // The scheme probe a loopback registry gets is answered, not counted.
                if path != "/v2/" {
                    seen.push(if authed { format!("{path} (with credentials)") } else { path.clone() });
                }
                let (status, body, kind): (u16, Vec<u8>, &str) = if path == "/v2/" {
                    (200, b"{}".to_vec(), "application/json")
                } else if let Some(reference) = path.split_once("/manifests/").map(|(_, r)| r) {
                    if manifest_status != 200 {
                        (manifest_status, Vec::new(), "application/json")
                    } else if reference.starts_with("sha256:") {
                        (200, manifest.clone().into_bytes(), "application/vnd.docker.distribution.manifest.v2+json")
                    } else {
                        (200, index.clone().into_bytes(), "application/vnd.oci.image.index.v1+json")
                    }
                } else if let Some(digest) = path.split_once("/blobs/").map(|(_, d)| d) {
                    if digest == config_digest {
                        (200, config.clone(), "application/octet-stream")
                    } else if digest == layer_digest && let Some(bytes) = &layer_bytes {
                        (200, bytes.clone(), "application/octet-stream")
                    } else {
                        (404, Vec::new(), "application/json")
                    }
                } else {
                    (404, Vec::new(), "application/json")
                };
                let head = format!("HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = c.write_all(head.as_bytes());
                let _ = c.write_all(&body);
            }
            seen
        });
        (host, served)
    }

    /// The shared pull agent is verified by the platform, not by a list of
    /// roots (owner commit 64abbba1; upstream's merged roots, Kiri-303, are
    /// not used for pulls), and so is the agent built for other settings.
    #[test]
    fn the_shared_agent_uses_the_platform_verifier() {
        for settings in [RegistrySettings::default(), RegistrySettings::new(&["registry.test:5000".to_owned()], 1, 1).unwrap()] {
            let agent = shared_agent(&settings);
            assert!(
                matches!(agent.config().tls_config().root_certs(), ureq::tls::RootCerts::PlatformVerifier),
                "{:?}",
                agent.config().tls_config().root_certs()
            );
            assert!(!agent.config().tls_config().disable_verification());
        }
    }

    /// A registry of one image whose manifest declares each layer with the
    /// size given, whatever the blob's length.
    fn sized_registry(layers: &[(&str, Vec<u8>, u64)], diff_ids: &[String]) -> PathServer {
        let config = serde_json::to_vec(&serde_json::json!({"architecture": "amd64", "os": "linux", "rootfs": {"type": "layers", "diff_ids": diff_ids}})).unwrap();
        let cfg_digest = sha256_digest(&config);
        let descs: Vec<serde_json::Value> = layers.iter().map(|(mt, b, size)| serde_json::json!({"mediaType": mt, "digest": sha256_digest(b), "size": size})).collect();
        let manifest = serde_json::to_vec(&serde_json::json!({"schemaVersion": 2, "mediaType": "application/vnd.docker.distribution.manifest.v2+json",
            "config": {"mediaType": "application/vnd.docker.container.image.v1+json", "digest": cfg_digest, "size": config.len()},
            "layers": descs})).unwrap();
        let mut blobs: Vec<(String, Vec<u8>)> = layers.iter().map(|(_, b, _)| (sha256_digest(b), b.clone())).collect();
        blobs.push((cfg_digest, config));
        path_server(move |path| {
            if path.contains("/manifests/") {
                return (200, "application/vnd.docker.distribution.manifest.v2+json", manifest.clone());
            }
            match blobs.iter().find(|(d, _)| path.ends_with(d.as_str())) {
                Some((_, b)) => (200, "application/octet-stream", b.clone()),
                None => (404, "application/json", b"{}".to_vec()),
            }
        })
    }

    /// Two images share a layer. The second's manifest names it by its
    /// right digest but with a wrong size, larger or smaller: that pull
    /// fails, as the registry protocol requires (the bytes received must be
    /// the size declared), and the blob the first image uses stays whole and
    /// in place, through the store's start-up check too. Nothing of the
    /// lying manifest is recorded.
    #[test]
    fn a_wrong_layer_size_fails_its_pull_and_harms_no_image_sharing_the_blob() {
        let root = std::env::temp_dir().join(format!("asagiri-lying-size-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let platform = Platform { os: "linux".into(), architecture: "amd64".into(), variant: None };
        let tar = fixture_tar(false);
        let blob = gzip(&tar);
        let real = blob.len() as u64;
        let diff = [sha256_digest(&tar)];
        let gz = "application/vnd.oci.image.layer.v1.tar+gzip";
        for (n, lie) in [real + 1, real - 1, real * 2, 1].into_iter().enumerate() {
            for native in [false, true] {
                let dir = root.join(format!("{n}-{native}"));
                let store = Store::open(&dir).unwrap();
                if native {
                    store.use_native_checks();
                }
                let good = sized_registry(&[(gz, blob.clone(), real)], &diff);
                test_client().pull(&store, &Reference::parse(&format!("{}/good:1", good.host)).unwrap(), &platform, &|_| {}).unwrap();
                let liar = sized_registry(&[(gz, blob.clone(), lie)], &diff);
                let err = test_client().pull(&store, &Reference::parse(&format!("{}/liar:1", liar.host)).unwrap(), &platform, &|_| {}).expect_err("a wrong size must fail the pull");
                assert!(err.to_string().contains("bytes") || err.to_string().contains("larger than request limit"), "size {lie}: {err}");
                let names: Vec<String> = store.images().unwrap().into_iter().map(|i| i.name).collect();
                assert_eq!(names.len(), 1, "size {lie}: only the good image is recorded: {names:?}");
                assert!(store.has_blob(&sha256_digest(&blob), real), "size {lie}: the shared blob is whole");
                // The next engine start.
                let again = Store::open(&dir).unwrap();
                again.use_native_checks();
                let repairs = again.check().unwrap();
                assert!(repairs.is_empty(), "size {lie}: {repairs:?}");
                assert_eq!(again.images().unwrap().len(), 1, "size {lie}");
                assert!(again.has_blob(&sha256_digest(&blob), real), "size {lie}: the shared blob survives the start-up check");
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pull_refuses_mismatched_diff_ids_polyglots_and_cleans_up_blobs() {
        use crate::diffid::testing::{gzip, layer_tar, polyglot, scratch, skippable, zstd};
        use serde_json::json;

        const TAR: &str = "application/vnd.oci.image.layer.v1.tar";
        const GZIP: &str = "application/vnd.oci.image.layer.v1.tar+gzip";
        const ZSTD: &str = "application/vnd.oci.image.layer.v1.tar+zstd";

        let binary_server = |cfg_val: &serde_json::Value, layers: &[(Vec<u8>, &str)]| -> String {
            let cfg_bytes = serde_json::to_vec(cfg_val).unwrap();
            let cfg_digest = sha256_digest(&cfg_bytes);
            let mut blobs = HashMap::from([(cfg_digest.clone(), cfg_bytes.clone())]);
            let mut descs = Vec::new();
            for (b, mt) in layers {
                let d = sha256_digest(b);
                descs.push(json!({"mediaType": mt, "digest": d, "size": b.len()}));
                blobs.insert(d, b.clone());
            }
            let manifest = serde_json::to_vec(&json!({
                "schemaVersion": 2,
                "mediaType": OCI_MANIFEST,
                "config": {"mediaType": "application/vnd.oci.image.config.v1+json", "digest": cfg_digest, "size": cfg_bytes.len()},
                "layers": descs,
            }))
            .unwrap();
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let host = format!("127.0.0.1:{}", listener.local_addr().unwrap().port());
            std::thread::spawn(move || {
                listener.set_nonblocking(true).unwrap();
                let end = Instant::now() + Duration::from_secs(10);
                while Instant::now() < end {
                    let Ok((mut c, _)) = listener.accept() else {
                        std::thread::sleep(Duration::from_millis(5));
                        continue;
                    };
                    c.set_nonblocking(false).unwrap();
                    let mut first = [0u8; 1];
                    if c.peek(&mut first).unwrap_or(0) == 1 && first[0] == 0x16 {
                        let _ = c.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        continue;
                    }
                    let mut head = Vec::new();
                    let mut b = [0u8; 1];
                    while !head.ends_with(b"\r\n\r\n") && c.read(&mut b).unwrap_or(0) == 1 {
                        head.push(b[0]);
                    }
                    let req = String::from_utf8_lossy(&head);
                    if req.is_empty() || req.starts_with("QUIT") {
                        break;
                    }
                    let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("");
                    let (status, ct, body): (u16, &str, &[u8]) = if path == "/v2/" {
                        (200, "application/json", b"{}")
                    } else if path.contains("/manifests/") {
                        (200, OCI_MANIFEST, &manifest)
                    } else if let Some((_, d)) = path.split_once("/blobs/")
                        && let Some(blob) = blobs.get(d)
                    {
                        (200, "application/octet-stream", blob)
                    } else {
                        (404, "text/plain", b"")
                    };
                    let _ = write!(c, "HTTP/1.1 {status} OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                    let _ = c.write_all(body);
                }
            });
            host
        };

        let store = Store::open(scratch("pull-diffids")).unwrap();
        let (real, other) = (layer_tar("etc/os-release", b"real\n"), layer_tar("etc/os-release", b"other\n"));
        let real_cfg = json!({"architecture": "arm64", "os": "linux", "config": {"Cmd": ["sh"]}, "rootfs": {"type": "layers", "diff_ids": [sha256_digest(&real)]}});
        let platform = Platform { os: "linux".into(), architecture: "arm64".into(), variant: None };
        let do_pull = |cfg_val: &serde_json::Value, layers: &[(Vec<u8>, &str)]| {
            let host = binary_server(cfg_val, layers);
            let res = test_client().pull(&store, &Reference::parse(&format!("{host}/t:1")).unwrap(), &platform, &|_| {});
            quit(&host);
            res
        };
        let blob_count = || std::fs::read_dir(store.root().join("blobs/sha256")).unwrap().count();

        let poly = polyglot(&real, b"evil\n");
        let poly_as_tar_cfg = json!({"architecture": "arm64", "os": "linux", "config": {}, "rootfs": {"type": "layers", "diff_ids": [sha256_digest(&poly)]}});
        let bad_type_cfg = json!({"architecture": "arm64", "os": "linux", "config": {}, "rootfs": {"type": "wrong", "diff_ids": [sha256_digest(&real)]}});
        let trailing_gz = [&gzip(&real)[..], b"trailing-evil"].concat();

        for (label, cfg_val, layers) in [
            ("wrong layer", &real_cfg, vec![(gzip(&other), GZIP)]),
            ("extra layer", &real_cfg, vec![(gzip(&real), GZIP), (gzip(&other), GZIP)]),
            ("missing layer", &real_cfg, vec![]),
            ("bad rootfs.type", &bad_type_cfg, vec![(gzip(&real), GZIP)]),
            ("polyglot tar diff_id", &poly_as_tar_cfg, vec![(poly, TAR)]),
            ("trailing gzip bytes", &real_cfg, vec![(trailing_gz, GZIP)]),
        ] {
            let err = do_pull(cfg_val, &layers).expect_err(label);
            assert!(matches!(&err, Error::Io(e) if e.kind() == io::ErrorKind::InvalidData), "{label}: {err}");
            assert!(store.images().unwrap().is_empty(), "{label}");
            assert_eq!(blob_count(), 0, "{label}: newly fetched blobs must be cleaned up");
        }

        // Valid multi-frame zstd image pulls and records cleanly; subsequent failed pull keeps its blobs.
        let (p1, p2) = real.split_at(512);
        let mf_zstd = [skippable(b"hdr"), zstd(p1), zstd(p2), skippable(b"toc")].concat();
        let pulled = do_pull(&real_cfg, &[(mf_zstd, ZSTD)]).unwrap();
        assert_eq!(pulled.layers.len(), 1);
        assert!(do_pull(&poly_as_tar_cfg, &[(gzip(&other), GZIP)]).is_err());
        assert!(store.has_blob(&pulled.layers[0].digest, pulled.layers[0].size));

        let _ = std::fs::remove_dir_all(store.root());
    }

    #[test]
    fn manifest_retries_transient_429_before_succeeding() {
        use std::io::{Read, Write};
        use std::sync::atomic::{AtomicBool, Ordering};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let host = addr.to_string();
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let stop_srv = stop.clone();
        let body = br#"{"schemaVersion":2,"mediaType":"application/vnd.oci.image.manifest.v2+json"}"#.to_vec();
        let server = std::thread::spawn(move || {
            let mut manifests = 0u32;
            for c in listener.incoming().flatten() {
                if stop_srv.load(Ordering::Relaxed) {
                    break;
                }
                let mut c = c;
                let mut buf = [0u8; 2048];
                let n = c.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]);
                if !head.starts_with("GET ") && !head.starts_with("HEAD ") {
                    continue;
                }
                let path = head.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("");
                if path == "/v2/" {
                    let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
                    continue;
                }
                if !path.contains("/manifests/") {
                    continue;
                }
                manifests += 1;
                if manifests < 3 {
                    let msg = br#"{"errors":[{"code":"TOO_MANY_REQUEST"}]}"#;
                    let reply = format!(
                        "HTTP/1.1 429 Too Many Requests\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        msg.len()
                    );
                    let _ = c.write_all(reply.as_bytes());
                    let _ = c.write_all(msg);
                } else {
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.oci.image.manifest.v2+json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = c.write_all(reply.as_bytes());
                    let _ = c.write_all(&body);
                }
                let _ = c.flush();
            }
            manifests
        });
        let client = Client::new();
        let r = Reference::parse(&format!("{host}/library/alpine:3.18")).unwrap();
        let (got, media_type) = client.manifest(&r, &r.reference).unwrap();
        stop.store(true, Ordering::Relaxed);
        let _ = std::net::TcpStream::connect(addr);
        assert_eq!(media_type, "application/vnd.oci.image.manifest.v2+json");
        assert!(got.starts_with(b"{\"schemaVersion\":2"));
        assert_eq!(server.join().unwrap(), 3);
    }
}
