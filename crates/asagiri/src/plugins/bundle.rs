//! Ed25519 publisher signing and hardened `.kpkg` bundle pack/extract (Boundary 3).
//!
//! A `.kpkg` file is a gzip-compressed tar archive containing `asagiri-plugin.toml`,
//! `plugin.wasm` (or digest-pinned image manifest), optional `mark.svg`/screenshots,
//! and an optional `asagiri-plugin.sig` Ed25519 signature over:
//!
//! ```text
//! asagiri-plugin-v1\n<id>\n<version>\n<folder_sha256>\n
//! ```
//!
//! `asagiri-plugin.sig` is excluded from `folder_sha256` so signing is idempotent and
//! verifies the exact canonical digest of all plugin content files.

use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use ring::rand::SystemRandom;
use ring::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use serde::{Deserialize, Serialize};

use super::{PLUGIN_SKIP_NAMES, folder_sha256, load_manifest};

// Proved by Verus (proofs/asagiri-bundle-kpkg-entry-budget.json).
mod kpkg_entry_budget;
use kpkg_entry_budget::{KpkgLimit, MAX_KPKG_EXTRACTED_BYTES, MAX_KPKG_FILES, kpkg_entry_budget};

/// Signature metadata file stored beside `asagiri-plugin.toml`.
pub const SIG_FILE: &str = "asagiri-plugin.sig";

/// File extension for distributed Asagiri plugin bundles.
pub const KPKG_EXT: &str = "kpkg";

/// The plugin directory's `index.json` address (`https://` only). Asagiri has no
/// directory of its own: with this unset (the default) no directory is fetched,
/// `search` and `install NAME` say so, and the catalogue lists only local folders.
pub const DIRECTORY_URL_ENV: &str = "ASAGIRI_PLUGIN_DIRECTORY_URL";
/// The Ed25519 root keys (`ed25519:<64 hex>`, comma or space separated) that must
/// sign the configured directory's `index.json`. No key is pinned in the binary.
pub const DIRECTORY_KEYS_ENV: &str = "ASAGIRI_PLUGIN_DIRECTORY_KEYS";

/// The answer when no plugin directory is configured.
pub const NO_DIRECTORY: &str =
    "no plugin directory configured (set ASAGIRI_PLUGIN_DIRECTORY_URL and ASAGIRI_PLUGIN_DIRECTORY_KEYS for the engine)";

/// A user-configured plugin directory: where its index is, the host every bundle
/// must come from, and the root keys its index must be signed with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directory {
    pub index_url: String,
    /// Lower-case host of `index_url`; bundles are downloaded only from it.
    pub host: String,
    /// `index_url` up to and including its last `/`; relative bundle names resolve here.
    pub base: String,
    pub keys: Vec<String>,
}

/// The directory configured in the environment, read at call time.
/// `Ok(None)` when none is configured; an error when the setting is unusable.
pub fn configured_directory() -> Result<Option<Directory>, String> {
    let url = std::env::var(DIRECTORY_URL_ENV).ok();
    let keys = std::env::var(DIRECTORY_KEYS_ENV).ok();
    directory_from(url.as_deref(), keys.as_deref())
}

/// Parse the two directory settings. Nothing here makes a request.
pub fn directory_from(url: Option<&str>, keys: Option<&str>) -> Result<Option<Directory>, String> {
    let Some(url) = url.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let host = super::manifest::url_host(url)
        .ok_or_else(|| format!("{DIRECTORY_URL_ENV} must be an https:// address with a host and no user or port"))?;
    if url.contains(['?', '#']) {
        return Err(format!("{DIRECTORY_URL_ENV} must not carry a query or fragment"));
    }
    let after_host = &url["https://".len()..];
    let Some(slash) = after_host.find('/') else {
        return Err(format!("{DIRECTORY_URL_ENV} must name the index file (https://host/path/index.json)"));
    };
    let path = &after_host[slash..];
    if path.ends_with('/') {
        return Err(format!("{DIRECTORY_URL_ENV} must name the index file (https://host/path/index.json)"));
    }
    let base = format!("https://{}{}", &after_host[..slash], &path[..=path.rfind('/').unwrap_or(0)]);
    let mut list = Vec::new();
    for k in keys.unwrap_or("").split([',', ' ', '\n', '\t']).map(str::trim).filter(|s| !s.is_empty()) {
        let k = k.to_ascii_lowercase();
        let ok = k
            .strip_prefix("ed25519:")
            .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()));
        if !ok {
            return Err(format!("{DIRECTORY_KEYS_ENV}: \"{k}\" is not an ed25519:<64 hex> key"));
        }
        if !list.contains(&k) {
            list.push(k);
        }
    }
    if list.is_empty() {
        return Err(format!("{DIRECTORY_URL_ENV} is set but {DIRECTORY_KEYS_ENV} is empty: the directory can't be verified"));
    }
    Ok(Some(Directory { index_url: url.to_owned(), host, base, keys: list }))
}

const MAX_SIG_BYTES: u64 = 4096;
const MAX_KPKG_COMPRESSED_BYTES: u64 = 32 << 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignatureFile {
    pub v: u8,
    pub pubkey: String,
    pub sig: String,
}

#[derive(Debug, Clone)]
pub struct SignedResult {
    pub id: String,
    pub version: String,
    pub digest: String,
    pub pubkey: String,
    pub sig_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct PackedResult {
    pub id: String,
    pub version: String,
    pub digest: String,
    pub pubkey: Option<String>,
    pub out_path: PathBuf,
    pub bytes: u64,
}

/// Returns true if `path` looks like a `.kpkg` bundle file.
pub fn is_kpkg_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(KPKG_EXT))
}

/// Default location for the user's Ed25519 publisher signing key (`~/.config/asagiri/publisher.key`).
pub fn default_key_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".config").join("asagiri").join("publisher.key")
}

/// Canonical domain-separated message signed by Ed25519.
pub fn signing_payload(id: &str, version: &str, digest: &str) -> String {
    format!("asagiri-plugin-v1\n{id}\n{version}\n{digest}\n")
}

/// Generate a new Ed25519 publisher keypair, write PKCS#8 bytes (hex) to `out_path` with `0600`
/// permissions, and return the public key formatted as `ed25519:<64 lowercase hex>`.
pub fn keygen(out_path: &Path) -> Result<String, String> {
    if out_path.exists() {
        return Err(format!(
            "key file already exists at {} (remove it or pass --out to avoid overwriting)",
            out_path.display()
        ));
    }
    let rng = SystemRandom::new();
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng)
        .map_err(|_| "failed to generate Ed25519 keypair".to_owned())?;
    let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref())
        .map_err(|_| "failed to parse generated Ed25519 keypair".to_owned())?;
    let pubkey = format!("ed25519:{}", hex_encode(kp.public_key().as_ref()));

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("can't create {}: {e}", parent.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
    }
    write_secret_file(out_path, format!("{}\n", hex_encode(pkcs8.as_ref())).as_bytes())?;
    Ok(pubkey)
}

/// Sign a plugin directory with the Ed25519 key at `key_path`, writing `asagiri-plugin.sig`.
pub fn sign_dir(dir: &Path, key_path: &Path) -> Result<SignedResult, String> {
    let kp = load_keypair(key_path)?;
    let manifest = load_manifest(dir)?;
    let digest = folder_sha256(dir)?;
    let payload = signing_payload(&manifest.id, &manifest.version, &digest);
    let sig = kp.sign(payload.as_bytes());
    let pubkey = format!("ed25519:{}", hex_encode(kp.public_key().as_ref()));
    let sig_file = SignatureFile {
        v: 1,
        pubkey: pubkey.clone(),
        sig: hex_encode(sig.as_ref()),
    };
    let sig_path = dir.join(SIG_FILE);
    let json = serde_json::to_string_pretty(&sig_file)
        .map_err(|e| format!("failed to serialize signature: {e}"))?;
    fs::write(&sig_path, format!("{json}\n"))
        .map_err(|e| format!("can't write {}: {e}", sig_path.display()))?;
    Ok(SignedResult {
        id: manifest.id,
        version: manifest.version,
        digest,
        pubkey,
        sig_path,
    })
}

/// Verify `asagiri-plugin.sig` in `dir` against `(id, version, digest)`.
/// - Returns `Ok(None)` if `asagiri-plugin.sig` is absent (unsigned local folder).
/// - Returns `Ok(Some(pubkey))` if `asagiri-plugin.sig` is present and cryptographically valid.
/// - Returns `Err(...)` (fails closed) if `asagiri-plugin.sig` is present but malformed or invalid.
pub fn verify_dir(dir: &Path, id: &str, version: &str, digest: &str) -> Result<Option<String>, String> {
    let sig_path = dir.join(SIG_FILE);
    let meta = match fs::symlink_metadata(&sig_path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("can't stat {}: {e}", sig_path.display())),
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err("asagiri-plugin.sig must be a regular file, not a symlink".into());
    }
    if meta.len() > MAX_SIG_BYTES {
        return Err("asagiri-plugin.sig exceeds size limit".into());
    }
    let raw = fs::read_to_string(&sig_path)
        .map_err(|e| format!("can't read {}: {e}", sig_path.display()))?;
    let parsed: SignatureFile = serde_json::from_str(&raw)
        .map_err(|e| format!("invalid asagiri-plugin.sig JSON: {e}"))?;
    if parsed.v != 1 {
        return Err(format!("unsupported asagiri-plugin.sig version {}", parsed.v));
    }
    let pub_hex = parsed
        .pubkey
        .strip_prefix("ed25519:")
        .ok_or_else(|| "invalid asagiri-plugin.sig pubkey format (expected ed25519:<hex>)".to_owned())?;
    let pk_bytes = hex_decode(pub_hex)?;
    if pk_bytes.len() != 32 {
        return Err("invalid Ed25519 public key length".into());
    }
    let sig_bytes = hex_decode(&parsed.sig)?;
    if sig_bytes.len() != 64 {
        return Err("invalid Ed25519 signature length".into());
    }
    let payload = signing_payload(id, version, digest);
    let verifier = UnparsedPublicKey::new(&ED25519, &pk_bytes);
    verifier
        .verify(payload.as_bytes(), &sig_bytes)
        .map_err(|_| "invalid Ed25519 plugin signature (files were modified or key does not match)".to_owned())?;
    Ok(Some(format!("ed25519:{}", pub_hex.to_ascii_lowercase())))
}

/// Sign a Plugin Directory `index.json` file with Asagiri's root Ed25519 private key,
/// writing `<index_path>.sig` beside it.
pub fn sign_index(index_path: &Path, key_path: &Path) -> Result<(PathBuf, String), String> {
    let kp = load_keypair(key_path)?;
    let bytes = fs::read(index_path)
        .map_err(|e| format!("can't read {}: {e}", index_path.display()))?;
    let mut msg = Vec::with_capacity(18 + bytes.len());
    msg.extend_from_slice(b"asagiri-directory-v1\n");
    msg.extend_from_slice(&bytes);
    let sig = kp.sign(&msg);
    let pubkey = format!("ed25519:{}", hex_encode(kp.public_key().as_ref()));
    let sig_file = SignatureFile {
        v: 1,
        pubkey: pubkey.clone(),
        sig: hex_encode(sig.as_ref()),
    };
    let sig_path = PathBuf::from(format!("{}.sig", index_path.display()));
    let json = serde_json::to_string_pretty(&sig_file)
        .map_err(|e| format!("failed to serialize index signature: {e}"))?;
    fs::write(&sig_path, format!("{json}\n"))
        .map_err(|e| format!("can't write {}: {e}", sig_path.display()))?;
    Ok((sig_path, pubkey))
}

/// Verify `index.json` bytes and its `.sig` JSON strictly against `trusted_pubkeys`
/// (pinned root keys). Fails closed if the key is not pinned or bytes were modified.
pub fn verify_index_bytes(index_bytes: &[u8], sig_json: &str, trusted_pubkeys: &[&str]) -> Result<String, String> {
    if trusted_pubkeys.is_empty() {
        return Err("no pinned directory root public keys configured".into());
    }
    let parsed: SignatureFile = serde_json::from_str(sig_json)
        .map_err(|e| format!("invalid index signature JSON: {e}"))?;
    if parsed.v != 1 {
        return Err(format!("unsupported index signature version {}", parsed.v));
    }
    let pub_norm = parsed.pubkey.to_ascii_lowercase();
    if !trusted_pubkeys.iter().any(|k| k.eq_ignore_ascii_case(&pub_norm)) {
        return Err("index signed by untrusted key (not in pinned directory root keys)".into());
    }
    let pub_hex = pub_norm
        .strip_prefix("ed25519:")
        .ok_or_else(|| "invalid pubkey format".to_owned())?;
    let pk_bytes = hex_decode(pub_hex)?;
    let sig_bytes = hex_decode(&parsed.sig)?;
    if pk_bytes.len() != 32 || sig_bytes.len() != 64 {
        return Err("invalid Ed25519 key or signature length".into());
    }
    let mut msg = Vec::with_capacity(18 + index_bytes.len());
    msg.extend_from_slice(b"asagiri-directory-v1\n");
    msg.extend_from_slice(index_bytes);
    UnparsedPublicKey::new(&ED25519, &pk_bytes)
        .verify(&msg, &sig_bytes)
        .map_err(|_| "invalid directory index signature".to_owned())?;
    Ok(pub_norm)
}

/// Fetch the configured directory's `index.json` and `.sig`, verify the Ed25519
/// signature strictly against its configured root keys, and return `(json, root_pubkey)`.
/// Callers get `dir` from [`configured_directory`], so nothing is fetched when none is set.
pub fn fetch_verified_directory_from(dir: &Directory) -> Result<(serde_json::Value, String), String> {
    const MAX_INDEX_BYTES: u64 = 2 << 20;
    const MAX_SIG_RESP_BYTES: u64 = 4096;

    // No redirects: the index, its signature and every bundle come from the configured host.
    let tls = asagiri_image::tls_config(&asagiri_image::roots::trusted());
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(std::time::Duration::from_secs(10)))
        .max_redirects(0)
        .build()
        .into();

    let mut idx_resp = agent
        .get(&dir.index_url)
        .call()
        .map_err(|e| format!("failed to fetch plugin directory: {e}"))?;
    let mut idx_bytes = Vec::new();
    idx_resp
        .body_mut()
        .as_reader()
        .take(MAX_INDEX_BYTES + 1)
        .read_to_end(&mut idx_bytes)
        .map_err(|e| format!("failed to read plugin directory: {e}"))?;
    if idx_bytes.len() as u64 > MAX_INDEX_BYTES {
        return Err("plugin directory index exceeds 2 MB limit".into());
    }

    let sig_url = format!("{}.sig", dir.index_url);
    let mut sig_resp = agent
        .get(&sig_url)
        .call()
        .map_err(|e| format!("failed to fetch directory signature: {e}"))?;
    let mut sig_bytes = Vec::new();
    sig_resp
        .body_mut()
        .as_reader()
        .take(MAX_SIG_RESP_BYTES + 1)
        .read_to_end(&mut sig_bytes)
        .map_err(|e| format!("failed to read directory signature: {e}"))?;
    if sig_bytes.len() as u64 > MAX_SIG_RESP_BYTES {
        return Err("directory signature exceeds size limit".into());
    }
    let sig_str = std::str::from_utf8(&sig_bytes)
        .map_err(|_| "directory signature is not valid UTF-8".to_owned())?;

    let keys: Vec<&str> = dir.keys.iter().map(String::as_str).collect();
    let verified_by = verify_index_bytes(&idx_bytes, sig_str, &keys)?;
    let parsed: serde_json::Value = serde_json::from_slice(&idx_bytes)
        .map_err(|e| format!("invalid plugin directory JSON: {e}"))?;
    Ok((parsed, verified_by))
}

/// Resolve a directory entry's `bundle` / `url` field to an allowed HTTPS URL.
/// Relative names (e.g. `cloudflare-tunnel-0.2.0.kpkg`) resolve under the
/// configured directory's base address; absolute URLs must use HTTPS on the
/// configured directory's own host.
pub(crate) fn resolve_catalog_bundle_url(raw: &str, dir: &Directory) -> Result<String, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("bundle URL is empty".into());
    }
    if let Some(host) = super::manifest::url_host(raw) {
        if host == dir.host {
            return Ok(raw.to_owned());
        }
        return Err(format!("refused bundle host \"{host}\": must be the plugin directory's host {}", dir.host));
    }
    if super::manifest::safe_file_name(raw) && raw.ends_with(&format!(".{KPKG_EXT}")) {
        return Ok(format!("{}{raw}", dir.base));
    }
    Err(format!("invalid bundle reference \"{raw}\""))
}

/// The chip this Asagiri runs on, as the directory names it. A plugin that runs
/// as a container is built for one chip, and the engine's chip is this one.
fn host_chip() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        other => other,
    }
}

/// Which bundle of a directory entry to download on `chip`, and the SHA-256 it
/// must have. An entry with a `bundles` map names one bundle for each chip
/// (`{"arm64": {"file": …, "sha256": …}, "amd64": {…}}`) and only the one for
/// this chip is taken: a bundle built for another chip can't run here. An entry
/// without the map has one bundle for every chip (`bundle` or `url`). A bundle
/// without a `sha256` is refused, so the directory's signature covers its bytes.
pub(crate) fn catalog_bundle_ref(entry: &serde_json::Value, chip: &str) -> Result<(String, String), String> {
    let text = |v: &serde_json::Value, k: &str| v.get(k).and_then(serde_json::Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    let digest = |v: &serde_json::Value| {
        text(v, "sha256")
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| "lists no valid sha256 for its bundle; refusing to download it".to_owned())
    };
    if let Some(per_chip) = entry.get("bundles").and_then(serde_json::Value::as_object).filter(|m| !m.is_empty()) {
        let b = per_chip.get(chip).ok_or_else(|| format!("has no bundle for this computer's chip ({chip})"))?;
        let file = text(b, "file").or_else(|| text(b, "url")).ok_or_else(|| format!("has no bundle for this computer's chip ({chip})"))?;
        return Ok((file, digest(b)?));
    }
    let file = text(entry, "bundle").or_else(|| text(entry, "url")).ok_or_else(|| "has no downloadable bundle yet".to_owned())?;
    Ok((file, digest(entry)?))
}

/// Download a `.kpkg` bundle by plugin id from the configured, verified directory,
/// verifying its size and its listed SHA-256, and return the raw bytes.
pub fn download_catalog_bundle_bytes(plugin_id: &str) -> Result<Vec<u8>, String> {
    if !super::manifest::valid_id(plugin_id) {
        return Err(format!("invalid plugin id \"{plugin_id}\""));
    }
    let dir = configured_directory()?.ok_or_else(|| NO_DIRECTORY.to_owned())?;
    let (index, _verified_by) = fetch_verified_directory_from(&dir)?;
    let plugins = index
        .get("plugins")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "plugin directory missing plugins array".to_owned())?;
    let entry = plugins
        .iter()
        .find(|p| p.get("id").and_then(serde_json::Value::as_str) == Some(plugin_id))
        .ok_or_else(|| format!("plugin \"{plugin_id}\" not found in the plugin directory"))?;
    let (raw_bundle, want_sha) = catalog_bundle_ref(entry, host_chip()).map_err(|e| format!("plugin \"{plugin_id}\" {e}"))?;
    let url = resolve_catalog_bundle_url(&raw_bundle, &dir)?;

    let tls = asagiri_image::tls_config(&asagiri_image::roots::trusted());
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .max_redirects(0)
        .build()
        .into();

    let mut resp = agent
        .get(&url)
        .call()
        .map_err(|e| format!("failed to download {plugin_id} bundle: {e}"))?;
    let mut bytes = Vec::new();
    resp.body_mut()
        .as_reader()
        .take(MAX_KPKG_COMPRESSED_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("failed to read {plugin_id} bundle: {e}"))?;
    if bytes.len() as u64 > MAX_KPKG_COMPRESSED_BYTES {
        return Err(format!("{plugin_id} bundle exceeds maximum size limit"));
    }
    {
        use sha2::{Digest as _, Sha256};
        let mut h = Sha256::new();
        h.update(&bytes);
        let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if !got.eq_ignore_ascii_case(&want_sha) {
            return Err(format!("bundle digest mismatch for {plugin_id}: expected {want_sha}, got {got}"));
        }
    }
    Ok(bytes)
}

/// Pack a validated plugin directory into a `.kpkg` (`.tar.gz`) archive.
/// If `key_path` is provided, signs the directory before packing.
pub fn pack_dir(dir: &Path, out_path: Option<&Path>, key_path: Option<&Path>) -> Result<PackedResult, String> {
    let manifest = load_manifest(dir)?;
    let pubkey = if let Some(kp) = key_path {
        Some(sign_dir(dir, kp)?.pubkey)
    } else {
        let digest = folder_sha256(dir)?;
        verify_dir(dir, &manifest.id, &manifest.version, &digest)?
    };
    let digest = folder_sha256(dir)?;
    let dest = out_path.map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(format!("{}-{}.{KPKG_EXT}", manifest.id, manifest.version))
    });

    let mut files = Vec::new();
    collect_pack_files(dir, dir, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let file = fs::File::create(&dest)
        .map_err(|e| format!("can't create {}: {e}", dest.display()))?;
    let gz = GzEncoder::new(file, Compression::default());
    let mut tar = tar::Builder::new(gz);
    tar.mode(tar::HeaderMode::Deterministic);
    for (rel, full) in &files {
        tar.append_path_with_name(full, rel)
            .map_err(|e| format!("failed to add {rel} to bundle: {e}"))?;
    }
    let gz = tar
        .into_inner()
        .map_err(|e| format!("failed to finalize tar archive: {e}"))?;
    gz.finish()
        .map_err(|e| format!("failed to finish gzip stream: {e}"))?;

    let bytes = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    Ok(PackedResult {
        id: manifest.id,
        version: manifest.version,
        digest,
        pubkey,
        out_path: dest,
        bytes,
    })
}

/// Extract a `.kpkg` archive safely into `dst_dir`.
/// Refuses symlinks, hardlinks, device nodes, absolute paths, `..`, zip bombs (>64 MB),
/// and archives with >500 files.
pub fn extract_kpkg(kpkg_path: &Path, dst_dir: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(kpkg_path)
        .map_err(|e| format!("can't stat {}: {e}", kpkg_path.display()))?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err(".kpkg bundle must be a regular file, not a symlink".into());
    }
    if meta.len() > MAX_KPKG_COMPRESSED_BYTES {
        return Err(".kpkg bundle exceeds 32 MB compressed size limit".into());
    }
    let f = fs::File::open(kpkg_path)
        .map_err(|e| format!("can't open {}: {e}", kpkg_path.display()))?;
    let gz = GzDecoder::new(f);
    let mut archive = tar::Archive::new(gz.take(MAX_KPKG_EXTRACTED_BYTES + 1));

    create_staging_dir_all(dst_dir, Path::new(""))
        .map_err(|e| format!("can't create staging dir: {e}"))?;

    let mut file_count = 0usize;
    let mut total_bytes = 0u64;
    let mut seen_paths = std::collections::HashSet::new();
    let entries = archive
        .entries()
        .map_err(|e| format!("invalid .kpkg archive: {e}"))?;

    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| format!("corrupt .kpkg entry: {e}"))?;
        let etype = entry.header().entry_type();
        let raw_path = entry
            .path()
            .map_err(|e| format!("invalid path in .kpkg: {e}"))?
            .into_owned();
        let rel = sanitize_tar_rel(&raw_path)?;

        // H1: refuse any path component that folder_sha256 skips (.git, target, node_modules, .DS_Store)
        // and refuse nested asagiri-plugin.sig files so unsigned files can never ride inside a signed .kpkg.
        for comp in rel.components() {
            if let Component::Normal(part) = comp {
                let s = part.to_string_lossy();
                if PLUGIN_SKIP_NAMES.contains(&s.as_ref()) {
                    return Err(format!("refusing disallowed entry {} in .kpkg", rel.display()));
                }
            }
        }
        if rel.file_name().is_some_and(|n| n == SIG_FILE) && rel != Path::new(SIG_FILE) {
            return Err(format!("refusing nested {SIG_FILE} at {}", rel.display()));
        }

        if etype.is_dir() {
            if !rel.as_os_str().is_empty() {
                create_staging_dir_all(dst_dir, &rel)
                    .map_err(|e| format!("can't create dir in staging: {e}"))?;
            }
            continue;
        }
        if !etype.is_file() {
            return Err(format!(
                "refusing non-regular entry {} in .kpkg (symlinks and special files are not allowed)",
                raw_path.display()
            ));
        }
        if !seen_paths.insert(rel.clone()) {
            return Err(format!("duplicate entry {} in .kpkg", rel.display()));
        }

        let size = entry.size();
        let (files, total, read_limit) = kpkg_entry_budget(file_count, total_bytes, size).map_err(|limit| match limit {
            KpkgLimit::Files => format!(".kpkg exceeds {MAX_KPKG_FILES} file limit"),
            KpkgLimit::Bytes => ".kpkg exceeds 64 MB extracted size limit".to_owned(),
        })?;
        file_count = files;
        total_bytes = total;

        let out_path = dst_dir.join(&rel);
        if let Some(parent_rel) = rel.parent() && !parent_rel.as_os_str().is_empty() {
            create_staging_dir_all(dst_dir, parent_rel)
                .map_err(|e| format!("can't create parent dir: {e}"))?;
        }
        let executable = entry.header().mode().ok().is_some_and(|m| (m & 0o111) != 0);
        let mut buf = Vec::with_capacity(size.min(1 << 20) as usize);
        let mut limited = (&mut entry).take(read_limit);
        limited
            .read_to_end(&mut buf)
            .map_err(|e| format!("failed reading {} from .kpkg: {e}", rel.display()))?;
        if (buf.len() as u64) > MAX_KPKG_EXTRACTED_BYTES {
            return Err(".kpkg exceeds 64 MB extracted size limit".into());
        }
        write_new_file_nofollow(&out_path, &buf, executable)?;
    }
    Ok(())
}

/// Create `root` and every directory component of `rel` inside it with explicit
/// `0755` permissions on Unix so a stricter daemon umask (such as
/// `asagiri.service`'s `UMask=0027`) does not leave container plugin build-context
/// directories `0750` and untraversable by non-root plugin containers.
fn create_staging_dir_all(root: &Path, rel: &Path) -> io::Result<()> {
    fs::create_dir_all(root)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root, fs::Permissions::from_mode(0o755))?;
    }
    let mut cur = root.to_path_buf();
    for comp in rel.components() {
        if let Component::Normal(part) = comp {
            cur.push(part);
            fs::create_dir_all(&cur)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&cur, fs::Permissions::from_mode(0o755))?;
            }
        }
    }
    Ok(())
}

fn write_new_file_nofollow(path: &Path, data: &[u8], executable: bool) -> Result<(), String> {
    use std::io::Write;
    let mut opts = fs::OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    let mode = if executable { 0o755 } else { 0o644 };
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(mode).custom_flags(libc::O_NOFOLLOW);
    }
    let mut f = opts
        .open(path)
        .map_err(|e| format!("can't create extracted file {}: {e}", path.display()))?;
    f.write_all(data)
        .map_err(|e| format!("can't write extracted file {}: {e}", path.display()))?;
    // Apply exact mode via fchmod on the open descriptor so a stricter daemon
    // umask (such as asagiri.service's UMask=0027) does not leave files 0640 and
    // unreadable inside non-root container plugin builds.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(fs::Permissions::from_mode(mode))
            .map_err(|e| format!("can't set permissions on extracted file {}: {e}", path.display()))?;
    }
    let _ = executable;
    Ok(())
}

fn sanitize_tar_rel(p: &Path) -> Result<PathBuf, String> {
    let s = p.to_str().ok_or_else(|| "non-UTF-8 path in .kpkg".to_owned())?;
    if s.contains('\\') || s.contains('\0') {
        return Err(format!("invalid path in .kpkg: {s}"));
    }
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(part) => out.push(part),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("path traversal rejected in .kpkg: {s}"));
            }
        }
    }
    Ok(out)
}

fn collect_pack_files(root: &Path, cur: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let entries = fs::read_dir(cur)
        .map_err(|e| format!("can't read {}: {e}", cur.display()))?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if PLUGIN_SKIP_NAMES.contains(&name_str.as_ref()) {
            continue;
        }
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| format!("can't stat {}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!("plugin folder contains a symlink ({}), which is not allowed", path.display()));
        }
        if meta.is_dir() {
            collect_pack_files(root, &path, out)?;
        } else if meta.is_file() {
            if out.len() >= MAX_KPKG_FILES {
                return Err(format!("plugin folder exceeds {MAX_KPKG_FILES} file limit"));
            }
            let rel = path
                .strip_prefix(root)
                .map_err(|_| "invalid relative path".to_owned())?
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, path));
        }
    }
    Ok(())
}

fn load_keypair(key_path: &Path) -> Result<Ed25519KeyPair, String> {
    let meta = fs::symlink_metadata(key_path)
        .map_err(|e| format!("can't stat key {}: {e}", key_path.display()))?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err("signing key must be a regular file, not a symlink".into());
    }
    let raw = fs::read_to_string(key_path)
        .map_err(|e| format!("can't read key {}: {e}", key_path.display()))?;
    let bytes = hex_decode(raw.trim())?;
    Ed25519KeyPair::from_pkcs8(&bytes)
        .map_err(|_| format!("invalid Ed25519 PKCS#8 key in {}", key_path.display()))
}

fn write_secret_file(path: &Path, data: &[u8]) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| format!("can't create {}: {e}", path.display()))?;
        f.write_all(data)
            .map_err(|e| format!("can't write {}: {e}", path.display()))?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        fs::write(path, data).map_err(|e| format!("can't write {}: {e}", path.display()))
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn hex_decode(s: &str) -> Result<Vec<u8>, String> {
    if !s.len().is_multiple_of(2) {
        return Err("odd hex length".into());
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        let hi = from_hex(pair[0]).ok_or_else(|| "invalid hex character".to_owned())?;
        let lo = from_hex(pair[1]).ok_or_else(|| "invalid hex character".to_owned())?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_bundle_is_picked_for_this_chip() {
        let (aa, bb, cc) = ("a".repeat(64), "b".repeat(64), "c".repeat(64));
        let entry = serde_json::json!({
            "bundle": "p-1.0.0-arm64.kpkg", "sha256": aa,
            "bundles": {
                "arm64": { "file": "p-1.0.0-arm64.kpkg", "sha256": aa },
                "amd64": { "file": "p-1.0.0-amd64.kpkg", "sha256": bb }
            }
        });
        assert_eq!(catalog_bundle_ref(&entry, "arm64").unwrap(), ("p-1.0.0-arm64.kpkg".to_owned(), aa.clone()));
        // The other chip gets its own file and its own digest, never the top-level pair.
        assert_eq!(catalog_bundle_ref(&entry, "amd64").unwrap(), ("p-1.0.0-amd64.kpkg".to_owned(), bb.clone()));
        // A chip the plugin wasn't built for is refused, not handed another chip's bundle.
        let err = catalog_bundle_ref(&entry, "riscv64").unwrap_err();
        assert!(err.contains("riscv64"), "got: {err}");
        // One bundle for every chip: an entry with no map.
        let one = serde_json::json!({ "bundle": "w-1.0.0.kpkg", "sha256": cc });
        assert_eq!(catalog_bundle_ref(&one, "amd64").unwrap(), ("w-1.0.0.kpkg".to_owned(), cc.clone()));
        // No sha256 (or a malformed one) fails closed: the signed index must pin the bytes.
        let err = catalog_bundle_ref(&serde_json::json!({ "url": "https://plugins.example.org/w.kpkg" }), "arm64").unwrap_err();
        assert!(err.contains("sha256"), "got: {err}");
        assert!(catalog_bundle_ref(&serde_json::json!({ "bundle": "w.kpkg", "sha256": "aa" }), "arm64").is_err());
        assert!(catalog_bundle_ref(&serde_json::json!({ "bundles": { "arm64": { "file": "w.kpkg" } } }), "arm64").is_err());
        assert!(catalog_bundle_ref(&serde_json::json!({ "id": "x" }), "arm64").is_err());
        assert!(catalog_bundle_ref(&serde_json::json!({ "bundles": { "arm64": {} } }), "arm64").is_err());
    }

    #[test]
    fn no_directory_is_configured_by_default() {
        assert_eq!(directory_from(None, None), Ok(None));
        assert_eq!(directory_from(Some(""), Some("")), Ok(None));
        assert_eq!(directory_from(Some("  "), None), Ok(None));
    }

    #[test]
    fn directory_settings_are_checked_without_a_request() {
        let key = format!("ed25519:{}", "Ab".repeat(32));
        let dir = directory_from(Some("https://Plugins.Example.org/asagiri/index.json"), Some(&format!(" {key} ,{key}")))
            .unwrap()
            .unwrap();
        assert_eq!(dir.host, "plugins.example.org");
        assert_eq!(dir.base, "https://Plugins.Example.org/asagiri/");
        assert_eq!(dir.keys, vec![key.to_ascii_lowercase()]);
        // A URL with no keys can't be verified: refused before any request.
        assert!(directory_from(Some("https://plugins.example.org/index.json"), None).is_err());
        for bad in [
            "http://plugins.example.org/index.json",
            "https://plugins.example.org",
            "https://plugins.example.org/",
            "https://user@plugins.example.org/index.json",
            "https://plugins.example.org:8443/index.json",
            "https://plugins.example.org/index.json?x=1",
            "file:///etc/index.json",
        ] {
            assert!(directory_from(Some(bad), Some(&key)).is_err(), "{bad} must be refused");
        }
        assert!(directory_from(Some("https://plugins.example.org/index.json"), Some("ed25519:abc")).is_err());
    }

    #[test]
    fn bundle_urls_come_only_from_the_directory_host() {
        let key = format!("ed25519:{}", "0".repeat(64));
        let dir = directory_from(Some("https://plugins.example.org/asagiri/index.json"), Some(&key)).unwrap().unwrap();
        assert_eq!(resolve_catalog_bundle_url("w-1.0.0.kpkg", &dir).unwrap(), "https://plugins.example.org/asagiri/w-1.0.0.kpkg");
        assert_eq!(
            resolve_catalog_bundle_url("https://plugins.example.org/b/w.kpkg", &dir).unwrap(),
            "https://plugins.example.org/b/w.kpkg"
        );
        for bad in [
            "https://github.com/x/y/releases/download/v1/w.kpkg",
            "https://evil.example.org/w.kpkg",
            "http://plugins.example.org/w.kpkg",
            "../w.kpkg",
            "w.tar.gz",
            "",
        ] {
            assert!(resolve_catalog_bundle_url(bad, &dir).is_err(), "{bad} must be refused");
        }
    }

    fn make_sample_dir(root: &Path, name: &str) -> PathBuf {
        let d = root.join(name);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("plugin.wasm"), b"\0asm\x01\0\0\0").unwrap();
        fs::write(
            d.join("asagiri-plugin.toml"),
            format!("name = \"{name}\"\ntitle = \"Demo\"\nversion = \"1.0.0\"\npublisher = \"acme\"\napi = \"1\"\n[run]\nwasm = \"plugin.wasm\"\n"),
        )
        .unwrap();
        d
    }

    #[test]
    fn boundary3_ed25519_sign_verify_and_tamper_detection() {
        let root = std::env::temp_dir().join(format!("asagiri-b3-sig-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = make_sample_dir(&root, "sig-demo");
        let key = root.join("pub.key");

        let pubkey = keygen(&key).expect("keygen");
        assert!(pubkey.starts_with("ed25519:") && pubkey.len() == 8 + 64);

        // Unsigned dir returns Ok(None)
        let d0 = folder_sha256(&dir).unwrap();
        assert_eq!(verify_dir(&dir, "sig-demo", "1.0.0", &d0).unwrap(), None);

        // Signed dir verifies with exact pubkey
        let signed = sign_dir(&dir, &key).expect("sign");
        assert_eq!(signed.pubkey, pubkey);
        let d1 = folder_sha256(&dir).unwrap();
        assert_eq!(d0, d1, "asagiri-plugin.sig must not alter folder_sha256");
        assert_eq!(verify_dir(&dir, "sig-demo", "1.0.0", &d1).unwrap(), Some(pubkey.clone()));

        // Tampering with plugin.wasm invalidates signature
        fs::write(dir.join("plugin.wasm"), b"\0asm\x01\0\0\x01").unwrap();
        let d_tampered = folder_sha256(&dir).unwrap();
        assert!(verify_dir(&dir, "sig-demo", "1.0.0", &d_tampered).is_err());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn boundary3_kpkg_pack_extract_roundtrip_and_traversal_rejection() {
        let root = std::env::temp_dir().join(format!("asagiri-b3-kpkg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = make_sample_dir(&root, "kpkg-demo");
        let key = root.join("pub.key");
        let pubkey = keygen(&key).unwrap();

        let out_kpkg = root.join("kpkg-demo-1.0.0.kpkg");
        let packed = pack_dir(&dir, Some(&out_kpkg), Some(&key)).expect("pack");
        assert_eq!(packed.pubkey.as_deref(), Some(pubkey.as_str()));
        assert!(packed.bytes > 0);

        let extracted = root.join("extracted");
        extract_kpkg(&out_kpkg, &extracted).expect("extract");
        let d = folder_sha256(&extracted).unwrap();
        assert_eq!(d, packed.digest);
        assert_eq!(verify_dir(&extracted, "kpkg-demo", "1.0.0", &d).unwrap(), Some(pubkey));

        // Craft a malicious .kpkg with a symlink entry — must be rejected
        let evil_kpkg = root.join("evil.kpkg");
        {
            let f = fs::File::create(&evil_kpkg).unwrap();
            let gz = GzEncoder::new(f, Compression::default());
            let mut tb = tar::Builder::new(gz);
            let mut hdr = tar::Header::new_gnu();
            hdr.set_entry_type(tar::EntryType::Symlink);
            hdr.set_size(0);
            hdr.set_mode(0o777);
            tb.append_link(&mut hdr, "escape.wasm", "/etc/passwd").unwrap();
            tb.into_inner().unwrap().finish().unwrap();
        }
        let evil_dst = root.join("evil-out");
        assert!(extract_kpkg(&evil_kpkg, &evil_dst).is_err(), "symlink in .kpkg must be rejected");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn boundary3_directory_index_sign_and_root_pin_verification() {
        let root = std::env::temp_dir().join(format!("asagiri-b3-idx-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let root_key = root.join("root.key");
        let attacker_key = root.join("attacker.key");
        let root_pub = keygen(&root_key).unwrap();
        let _attacker_pub = keygen(&attacker_key).unwrap();

        let idx_path = root.join("index.json");
        let idx_bytes = br#"{"schema":1,"plugins":[]}"#;
        fs::write(&idx_path, idx_bytes).unwrap();

        // Signed with pinned root key -> verifies
        let (sig_path, signed_pub) = sign_index(&idx_path, &root_key).unwrap();
        assert_eq!(signed_pub, root_pub);
        let sig_json = fs::read_to_string(&sig_path).unwrap();
        assert_eq!(
            verify_index_bytes(idx_bytes, &sig_json, &[root_pub.as_str()]).unwrap(),
            root_pub
        );

        // Tampered index.json -> fails closed
        assert!(verify_index_bytes(br#"{"schema":1,"plugins":["evil"]}"#, &sig_json, &[root_pub.as_str()]).is_err());

        // Signed with attacker's key (valid Ed25519, NOT pinned) -> fails closed
        let (bad_sig_path, _) = sign_index(&idx_path, &attacker_key).unwrap();
        let bad_sig_json = fs::read_to_string(&bad_sig_path).unwrap();
        assert!(verify_index_bytes(idx_bytes, &bad_sig_json, &[root_pub.as_str()]).is_err());

        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn extract_kpkg_sets_world_readable_modes_under_strict_umask_0027() {
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::process::CommandExt;

        const CHILD_ENV: &str = "ASAGIRI_TEST_KPKG_UMASK_CHILD";
        if std::env::var_os(CHILD_ENV).is_some() {
            let root = std::env::temp_dir().join(format!("asagiri-kpkg-umask-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            let src = make_sample_dir(&root, "umask-demo");
            fs::create_dir_all(src.join("certs")).unwrap();
            fs::write(src.join("certs/ca-certificates.crt"), b"---BEGIN CERT---\n").unwrap();
            fs::set_permissions(src.join("certs/ca-certificates.crt"), fs::Permissions::from_mode(0o644)).unwrap();
            fs::create_dir_all(src.join("bin")).unwrap();
            fs::write(src.join("bin/run.sh"), b"#!/bin/sh\nexit 0\n").unwrap();
            fs::set_permissions(src.join("bin/run.sh"), fs::Permissions::from_mode(0o755)).unwrap();

            let kpkg = root.join("umask-demo-1.0.0.kpkg");
            pack_dir(&src, Some(&kpkg), None).expect("pack");

            let out = root.join("extracted");
            extract_kpkg(&kpkg, &out).expect("extract under umask 0027");

            let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&out), 0o755, "staging root must be 0755 under umask 0027");
            assert_eq!(mode(&out.join("certs")), 0o755, "nested dir must be 0755 under umask 0027");
            assert_eq!(mode(&out.join("certs/ca-certificates.crt")), 0o644, "non-exec file must be 0644 under umask 0027");
            assert_eq!(mode(&out.join("bin/run.sh")), 0o755, "exec file must preserve 0755 under umask 0027");

            let _ = fs::remove_dir_all(&root);
            return;
        }

        let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
        cmd.arg("--exact")
            .arg("plugins::bundle::tests::extract_kpkg_sets_world_readable_modes_under_strict_umask_0027")
            .arg("--nocapture")
            .env(CHILD_ENV, "1");
        // SAFETY: libc::umask is async-signal-safe and mutates only the child's umask.
        unsafe {
            cmd.pre_exec(|| {
                libc::umask(0o027);
                Ok(())
            });
        }
        let out = cmd.output().expect("spawn umask child");
        assert!(
            out.status.success(),
            "umask 0027 child failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
