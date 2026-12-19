//! `docker import`, `docker load` and `docker save`: root filesystems and
//! image tarballs in Docker or OCI layout format. Archive blobs are streamed
//! to a temporary store, then the selected images and their blobs are published.

use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::diffid::MAX_IMAGE_UNPACK_BYTES;
use crate::reference::Reference;
use crate::registry::Platform;
use crate::store::{Image, Layer, RunConfig, Store};

/// Largest JSON file kept in memory while reading an archive.
const MAX_JSON: u64 = 4 << 20;
/// Maximum number of tar entries allowed in a single image archive.
/// Image archives carry manifests, configs, and layer blobs (not individual
/// files inside layers), so real archives stay orders of magnitude below this.
const MAX_ARCHIVE_ENTRIES: usize = 16_384;
/// Maximum recursion depth and total descriptors walked in an OCI index tree.
const MAX_OCI_DEPTH: usize = 8;
const MAX_OCI_STEPS: usize = 1024;

/// Imports an uncompressed root filesystem tar as a single image layer.
/// Validate while ingesting, before publishing a blob or an image record.
/// `config` supplies the platform, creation time and requested instructions.
/// At most [`MAX_IMAGE_UNPACK_BYTES`] are read, so a compressed upload that
/// expands without end cannot fill the store's disk.
pub fn import(store: &Store, name: Option<String>, config: Value, archive: impl Read) -> io::Result<Image> {
    import_capped(store, name, config, archive, MAX_IMAGE_UNPACK_BYTES)
}

fn import_capped(store: &Store, name: Option<String>, mut config: Value, archive: impl Read, max_bytes: u64) -> io::Result<Image> {
    let archive = BoundedReader::new(archive, max_bytes);
    if !config.is_object() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "image config must be an object"));
    }
    struct Recording<R> {
        reader: R,
        writer: crate::store::Ingest,
        bytes: u64,
    }
    impl<R: Read> Read for Recording<R> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.reader.read(buf)?;
            self.writer.write_all(&buf[..n])?;
            self.bytes += n as u64;
            Ok(n)
        }
    }
    let mut tar = tar::Archive::new(Recording { reader: archive, writer: store.ingest()?, bytes: 0 });
    for entry in tar.entries()? {
        io::copy(&mut entry?, &mut io::sink())?;
    }
    let mut recording = tar.into_inner();
    // Keep the tar's end padding, and finish the reader so a cut-short
    // upload or a compressed stream's bad checksum cannot pass validation.
    io::copy(&mut recording, &mut io::sink())?;
    if recording.bytes == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "root filesystem archive is empty"));
    }
    let (digest, size) = recording.writer.finish()?;
    config["rootfs"] = json!({"type": "layers", "diff_ids": [digest]});
    let mut writer = store.ingest()?;
    writer.write_all(&serde_json::to_vec(&config).map_err(io::Error::other)?)?;
    let (config_digest, _) = writer.finish()?;
    let image = from_config(name.unwrap_or_else(|| config_digest.clone()), &config_digest, &config,
        vec![Layer::new(digest, size, "application/vnd.oci.image.layer.v1.tar".into())]);
    store.put_image(image.clone())?;
    Ok(image)
}

/// Reads an archive into the store. Returns the images it named.
pub fn load(store: &Store, archive: impl Read) -> io::Result<Vec<Image>> {
    load_platforms(store, archive, &[])
}

/// As [`load`], but selects a platform for `docker load --platform`.
pub fn load_with_platform(store: &Store, archive: impl Read, platform: Option<&Platform>) -> io::Result<Vec<Image>> {
    load_platforms(store, archive, platform.map_or(&[], std::slice::from_ref))
}

/// As [`load`], keeping only the images for `platforms` when it is not empty.
pub fn load_platforms(store: &Store, archive: impl Read, platforms: &[Platform]) -> io::Result<Vec<Image>> {
    load_platforms_capped(store, archive, platforms, MAX_IMAGE_UNPACK_BYTES, MAX_ARCHIVE_ENTRIES)
}

fn load_platforms_capped(
    store: &Store,
    archive: impl Read,
    platforms: &[Platform],
    max_archive_bytes: u64,
    max_entries: usize,
) -> io::Result<Vec<Image>> {
    let stage = store.stage_archive()?;
    let mut tar = tar::Archive::new(BoundedReader::new(archive, max_archive_bytes));
    // Archive path → blob digest and size, for every regular file.
    let mut files: HashMap<String, (String, u64)> = HashMap::new();
    let mut manifest: Option<Vec<u8>> = None;
    let mut index: Option<Vec<u8>> = None;
    let mut oci_layout: Option<Vec<u8>> = None;
    let mut entry_count = 0usize;
    let mut declared_total = 0u64;
    for entry in tar.entries()? {
        let mut entry = entry?;
        entry_count += 1;
        if entry_count > max_entries {
            return Err(invalid(format!("archive has more than {max_entries} entries")));
        }
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path()?.to_string_lossy().trim_start_matches("./").to_owned();
        let declared = entry.header().size()?;
        // Refuse an oversized single entry or a multi-entry cumulative bomb
        // on the header before writing bytes to disk.
        entry_size_ok(&path, declared, max_archive_bytes)?;
        declared_total = declared_total
            .checked_add(declared)
            .filter(|&sum| sum <= max_archive_bytes)
            .ok_or_else(|| invalid(format!("archive entries exceed the {max_archive_bytes}-byte limit")))?;
        if path == "manifest.json" || path == "index.json" || path == "oci-layout" {
            let mut buf = Vec::new();
            (&mut entry).take(MAX_JSON + 1).read_to_end(&mut buf)?;
            if buf.len() as u64 > MAX_JSON {
                return Err(invalid(format!("{path} is larger than {MAX_JSON} bytes")));
            }
            match path.as_str() {
                "manifest.json" => manifest = Some(buf),
                "index.json" => index = Some(buf),
                _ => oci_layout = Some(buf),
            }
            continue;
        }
        // A hard link keeps a verified blob available throughout this load,
        // even if another process removes its image from the live store.
        if let Some(hex) = path.strip_prefix("blobs/sha256/")
            && hex.len() == 64
            && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            let digest = format!("sha256:{hex}");
            let size = entry.size();
            if store.has_blob(&digest, size)
                && std::fs::hard_link(store.blob_path(&digest)?, stage.0.blob_path(&digest)?).is_ok()
            {
                let mut hash = Sha256::new();
                let mut buffer = [0; 32768];
                loop {
                    let count = entry.read(&mut buffer)?;
                    if count == 0 { break; }
                    hash.update(&buffer[..count]);
                }
                if crate::store::hex(&hash.finalize()) != hex {
                    return Err(invalid(format!("archive blob {digest} is damaged")));
                }
                files.insert(path, (digest, size));
                continue;
            }
        }
        // In the classic layout the image config can be a top-level JSON file.
        let mut w = stage.0.ingest()?;
        io::copy(&mut entry, &mut w)?;
        let (digest, size) = w.finish()?;
        files.insert(path, (digest, size));
    }
    // A tar terminator can precede the upload's padding or framing trailer.
    // Require the complete reader before publishing any image records, so a
    // cut-short body is rejected and success cannot close an active upload.
    io::copy(&mut tar.into_inner(), &mut io::sink())?;
    // Live layers reused for empty placeholders stay pinned until published.
    let mut pins = Vec::new();
    // A docker-archive has manifest.json; an OCI layout has index.json. A
    // hybrid has both, and docker's wins: that keeps existing loads intact.
    let loaded = if let Some(manifest) = manifest {
        load_docker(&stage.0, store, &files, &manifest, platforms, &mut pins)?
    } else if let Some(index) = index {
        load_oci(&stage.0, &files, &index, oci_layout.as_deref(), platforms)?
    } else {
        return Err(invalid("not an image archive: no manifest.json or index.json"));
    };
    if !platforms.is_empty() && loaded.is_empty() {
        let wanted = platforms.iter().map(platform_name).collect::<Vec<_>>().join(", ");
        return Err(invalid(format!("requested platform ({wanted}) not found: image might be filtered out")));
    }
    if !loaded.is_empty() {
        store.publish_archive(&stage.0, &loaded)?;
    }
    Ok(loaded)
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// Refuses an archive entry whose header declares more than `limit` bytes
/// before copying its body to disk.
fn entry_size_ok(path: &str, declared: u64, limit: u64) -> io::Result<()> {
    if declared > limit {
        return Err(invalid(format!("{path} is {declared} bytes; one archive entry may be at most {limit}")));
    }
    Ok(())
}

/// Caps total bytes read from an archive stream (stopping gzip/zstd zip bombs,
/// PAX metadata floods, and multi-entry tar bombs before filling disk).
struct BoundedReader<R> {
    inner: R,
    read: u64,
    limit: u64,
}

impl<R> BoundedReader<R> {
    fn new(inner: R, limit: u64) -> Self {
        Self { inner, read: 0, limit }
    }
}

impl<R: Read> Read for BoundedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let remaining = self.limit.saturating_sub(self.read);
        if remaining == 0 {
            let mut probe = [0u8; 1];
            return if self.inner.read(&mut probe)? == 0 {
                Ok(0)
            } else {
                Err(invalid(format!("archive exceeds the {}-byte limit", self.limit)))
            };
        }
        let cap = (buf.len() as u64).min(remaining) as usize;
        let n = self.inner.read(&mut buf[..cap])?;
        self.read += n as u64;
        Ok(n)
    }
}

fn lookup(files: &HashMap<String, (String, u64)>, path: &str) -> io::Result<(String, u64)> {
    files.get(path.trim_start_matches("./")).cloned().ok_or_else(|| invalid(format!("archive is missing {path}")))
}

fn parse_repo_tag(tag: &str) -> io::Result<String> {
    let r = Reference::parse(tag).map_err(|e| invalid(e.to_string()))?;
    if tag.contains('@') || r.is_digest() {
        return Err(invalid(format!("invalid repo tag: {tag}")));
    }
    Ok(r.short())
}

/// Parses a `manifest.json` `RepoTags` entry on `docker load`. Besides plain
/// `repo:tag` references, accepts canonical `repo@sha256:<64-lowercase-hex>`
/// references written by `asagiri import` (#377, #872) so digest-pinned
/// images stay addressable by `repo@sha256:…` while [`from_config`] keeps
/// `digest == config_digest` (`RepoDigests` empty, preserving #506).
fn parse_docker_ref(tag: &str) -> io::Result<String> {
    let r = Reference::parse(tag).map_err(|e| invalid(e.to_string()))?;
    if r.is_digest() {
        let hex = crate::store::digest_hex(&r.reference).map_err(|e| invalid(e.to_string()))?;
        if !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(invalid(format!("invalid repo digest: {tag}")));
        }
    } else if tag.contains('@') {
        return Err(invalid(format!("invalid repo tag: {tag}")));
    }
    Ok(r.short())
}

fn load_docker(
    store: &Store,
    live: &Store,
    files: &HashMap<String, (String, u64)>,
    manifest: &[u8],
    platforms: &[Platform],
    pins: &mut Vec<crate::store::Pin>,
) -> io::Result<Vec<Image>> {
    let entries: Vec<Value> = serde_json::from_slice(manifest).map_err(|e| invalid(format!("manifest.json: {e}")))?;
    let mut loaded = Vec::new();
    for m in &entries {
        let (config_digest, _) = lookup(files, m["Config"].as_str().unwrap_or_default())?;
        let config: Value = serde_json::from_slice(&store.read_config(&config_digest)?)
            .map_err(|e| invalid(format!("image config: {e}")))?;
        if !platforms.is_empty() && !platforms.iter().any(|want| matches_platform(want, &config, &Value::Null)) {
            continue;
        }
        let diff_ids = crate::diffid::parse_config_diff_ids(&config).map_err(invalid)?;
        let raw_layers = m["Layers"].as_array().map_or(&[][..], Vec::as_slice);
        if diff_ids.len() != raw_layers.len() {
            return Err(invalid(format!("the image config lists {} layers, the image has {}", diff_ids.len(), raw_layers.len())));
        }
        let mut layers = Vec::with_capacity(raw_layers.len());
        for (l, want_diff_id) in raw_layers.iter().zip(&diff_ids) {
            let path = l.as_str().unwrap_or_default();
            let (digest, size) = lookup(files, path)?;
            // Spring Boot's ImageArchive and buildpack loaders emit zero-byte tar
            // placeholders for base layers already present in the local daemon (#1064).
            if size == 0 && *want_diff_id != digest {
                let Some((reused, pin)) = live.resolve_layer_by_diff_id(want_diff_id)? else {
                    return Err(invalid(format!(
                        "layer {path} is an empty placeholder in archive and diff_id {want_diff_id} is not present in local store"
                    )));
                };
                // The staged load checks and publishes from the stage: a layer
                // the live store has on disk is linked in, pinned until published.
                // An evicted one (only its diff_id recorded) has no blob to link.
                if let Ok(src) = live.blob_path(&reused.digest)
                    && src.is_file()
                {
                    match std::fs::hard_link(&src, store.blob_path(&reused.digest)?) {
                        Ok(()) => {}
                        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                        Err(e) => return Err(e),
                    }
                }
                pins.push(pin);
                layers.push(reused);
            } else {
                let media_type = media_type_of(&store.blob_path(&digest)?)?;
                layers.push(Layer::new(digest, size, media_type.to_owned()));
            }
        }
        store.check_diff_ids_with(&config, &layers, &|| false)?;
        let mut names = Vec::new();
        for t in m["RepoTags"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            names.push(parse_docker_ref(t)?);
        }
        // An untagged image is known by its id.
        let names = if names.is_empty() { vec![config_digest.clone()] } else { names };
        for name in names {
            loaded.push(from_config(name, &config_digest, &config, layers.clone()));
        }
    }
    Ok(loaded)
}

/// The digest and size of the blob a descriptor points to, checked against
/// the bytes in the archive: a malformed digest, a damaged or missing blob
/// or a wrong descriptor size is not a valid load.
fn descriptor_blob(files: &HashMap<String, (String, u64)>, descriptor: &Value) -> io::Result<(String, u64)> {
    let digest = descriptor["digest"].as_str().ok_or_else(|| invalid("OCI descriptor has no digest"))?;
    let hex = crate::store::digest_hex(digest).map_err(|e| invalid(e.to_string()))?;
    if !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(invalid(format!("invalid sha256 digest {digest:?}")));
    }
    let (actual, size) = lookup(files, &format!("blobs/sha256/{hex}"))?;
    if actual != digest {
        return Err(invalid(format!("OCI blob {digest} is damaged: its bytes hash to {actual}")));
    }
    if descriptor["size"].as_u64() != Some(size) {
        return Err(invalid(format!("OCI blob {digest} has an incorrect descriptor size")));
    }
    Ok((actual, size))
}

fn platform_name(platform: &Platform) -> String {
    match platform.variant.as_deref() {
        Some(variant) => format!("{platform}/{variant}"),
        None => platform.to_string(),
    }
}

fn matches_platform(want: &Platform, config: &Value, descriptor_platform: &Value) -> bool {
    let os = config["os"].as_str().or_else(|| descriptor_platform["os"].as_str()).unwrap_or("linux");
    let arch = config["architecture"].as_str().or_else(|| descriptor_platform["architecture"].as_str());
    let variant = config["variant"].as_str().filter(|v| !v.is_empty())
        .or_else(|| descriptor_platform["variant"].as_str().filter(|v| !v.is_empty()));
    let default_variant = match want.architecture.as_str() {
        "arm" => "v7",
        "arm64" => "v8",
        "amd64" => "v1",
        _ => "",
    };
    let variant = variant.unwrap_or(default_variant);
    os == want.os && arch == Some(want.architecture.as_str())
        && want.variant.as_deref().is_none_or(|v| v.trim_start_matches('v') == variant.trim_start_matches('v'))
}

struct Candidate {
    manifest: Value,
    config_digest: String,
    config: Value,
    tag: Option<String>,
    native: bool,
}

fn prefer_host(candidates: &mut Vec<Candidate>, include_untagged: bool) {
    let host_tags: HashSet<_> = candidates.iter().filter(|c| c.native).map(|c| c.tag.clone()).collect();
    candidates.retain(|c| c.native || (!include_untagged && c.tag.is_none()) || !host_tags.contains(&c.tag));
}

/// Whether `descriptor` is a non-image artifact or Buildx provenance attestation.
fn is_attestation(descriptor: &Value) -> bool {
    descriptor["annotations"]["vnd.docker.reference.type"].as_str() == Some("attestation-manifest")
        || descriptor["platform"]["os"].as_str() == Some("unknown")
        || descriptor["platform"]["architecture"].as_str() == Some("unknown")
        || descriptor["artifactType"].is_string()
}

/// The image name a descriptor's annotations give, else the one its parent
/// index gave. A name that is not a plain `repo:tag` reference is refused.
fn descriptor_tag(descriptor: &Value, parent_tag: Option<&str>) -> io::Result<Option<String>> {
    let annotations = &descriptor["annotations"];
    let tag = annotations["io.containerd.image.name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .or_else(|| annotations["org.opencontainers.image.ref.name"].as_str().filter(|name| !name.is_empty()))
        .map(|name| parse_repo_tag(name).map_err(|e| invalid(format!("invalid image ref name {name:?}: {e}"))))
        .transpose()?;
    Ok(tag.or_else(|| parent_tag.map(str::to_owned)))
}

/// Whether a descriptor's advertised platform rules out `want`.
fn advertised_mismatch(advertised: &Value, want: &Platform) -> bool {
    advertised["os"].as_str().is_some_and(|os| os != want.os)
        || advertised["architecture"].as_str().is_some_and(|arch| arch != want.architecture)
}

/// The image manifests under the entries of one index. Without requested
/// platforms, entries that name the same image keep those advertised for
/// this machine before any blob is read: a multi-platform layout may leave
/// out the other platforms' blobs. Below the top level (`depth > 0`) every
/// entry is a platform of one image, so untagged entries prefer the host too.
fn resolve_index(
    store: &Store,
    files: &HashMap<String, (String, u64)>,
    descriptors: &[Value],
    platforms: &[Platform],
    parent_tag: Option<&str>,
    depth: usize,
    steps: &mut usize,
) -> io::Result<Vec<Candidate>> {
    let include_untagged = depth > 0;
    let mut chosen: Vec<&Value> = descriptors.iter().filter(|d| !is_attestation(d)).collect();
    if platforms.is_empty() {
        let host = Platform::host_linux();
        let advertised_native = |d: &Value| matches_platform(&host, &Value::Null, &d["platform"]);
        let mut tags = Vec::with_capacity(chosen.len());
        for d in &chosen {
            tags.push(descriptor_tag(d, parent_tag)?);
        }
        let host_tags: HashSet<&Option<String>> = chosen.iter().zip(&tags)
            .filter(|(d, tag)| (include_untagged || tag.is_some()) && advertised_native(d))
            .map(|(_, tag)| tag)
            .collect();
        chosen = chosen.into_iter().zip(&tags)
            .filter(|(d, tag)| !host_tags.contains(tag) || advertised_native(d))
            .map(|(d, _)| d)
            .collect();
    }
    let mut all = Vec::new();
    for child in chosen {
        all.extend(oci_candidates(store, files, child, platforms, parent_tag, depth, steps)?);
    }
    if platforms.is_empty() {
        prefer_host(&mut all, include_untagged);
    }
    Ok(all)
}

/// Walks an OCI index down to image manifests. Index annotations supply the
/// tag to children without their own name.
fn oci_candidates(
    store: &Store,
    files: &HashMap<String, (String, u64)>,
    descriptor: &Value,
    platforms: &[Platform],
    tag: Option<&str>,
    depth: usize,
    steps: &mut usize,
) -> io::Result<Vec<Candidate>> {
    if depth > MAX_OCI_DEPTH {
        return Err(invalid("OCI index is nested too deeply"));
    }
    if *steps >= MAX_OCI_STEPS {
        return Err(invalid("OCI index has too many entries"));
    }
    *steps += 1;
    if let Some(media_type) = descriptor["mediaType"].as_str()
        && !matches!(media_type, "application/vnd.oci.image.index.v1+json"
            | "application/vnd.oci.image.manifest.v1+json"
            | "application/vnd.docker.distribution.manifest.list.v2+json"
            | "application/vnd.docker.distribution.manifest.v2+json")
    {
        return Ok(Vec::new());
    }
    let advertised = &descriptor["platform"];
    if !platforms.is_empty() && platforms.iter().all(|want| advertised_mismatch(advertised, want)) {
        return Ok(Vec::new());
    }
    let (digest, _) = descriptor_blob(files, descriptor)?;
    let doc: Value = serde_json::from_slice(&store.read_config(&digest)?).map_err(|e| invalid(format!("OCI blob: {e}")))?;
    let tag = descriptor_tag(descriptor, tag)?;
    if let Some(manifests) = doc["manifests"].as_array() {
        return resolve_index(store, files, manifests, platforms, tag.as_deref(), depth + 1, steps);
    }
    if doc["config"].is_object() && doc["layers"].is_array() {
        if doc["artifactType"].as_str().is_some() {
            return Ok(Vec::new());
        }
        let config_digest = descriptor_blob(files, &doc["config"])?.0;
        let config: Value = serde_json::from_slice(&store.read_config(&config_digest)?).map_err(|e| invalid(format!("image config: {e}")))?;
        if !platforms.is_empty() && !platforms.iter().any(|want| matches_platform(want, &config, advertised)) {
            return Ok(Vec::new());
        }
        let native = matches_platform(&Platform::host_linux(), &config, advertised);
        return Ok(vec![Candidate { manifest: doc, config_digest, config, tag, native }]);
    }
    Err(invalid(format!("OCI blob {digest} is neither an image manifest nor an index")))
}

fn load_oci(
    store: &Store,
    files: &HashMap<String, (String, u64)>,
    index: &[u8],
    oci_layout: Option<&[u8]>,
    platforms: &[Platform],
) -> io::Result<Vec<Image>> {
    if let Some(layout) = oci_layout {
        let v: Value = serde_json::from_slice(layout).map_err(|e| invalid(format!("oci-layout: {e}")))?;
        if v["imageLayoutVersion"].as_str() != Some("1.0.0") {
            return Err(invalid("unsupported oci-layout version"));
        }
    }
    let index: Value = serde_json::from_slice(index).map_err(|e| invalid(format!("index.json: {e}")))?;
    let descriptors = index["manifests"].as_array().ok_or_else(|| invalid("index.json has no manifests"))?;
    let mut steps = 0usize;
    let candidates = resolve_index(store, files, descriptors, platforms, None, 0, &mut steps)?;
    if candidates.is_empty() && platforms.is_empty() {
        return Err(invalid("OCI index contains no image manifests"));
    }
    let mut loaded = Vec::new();
    for candidate in candidates {
        let mut layers = Vec::new();
        for l in candidate.manifest["layers"].as_array().into_iter().flatten() {
            let (digest, size) = descriptor_blob(files, l)?;
            let sniffed = crate::diffid::sniff(&store.blob_path(&digest)?)?;
            if let Some(declared) = l["mediaType"].as_str().filter(|s| !s.is_empty()) {
                if !declared.starts_with("application/vnd.") || declared.bytes().any(|b| b.is_ascii_control() || b.is_ascii_whitespace()) {
                    return Err(invalid(format!("invalid layer mediaType {declared:?}")));
                }
                if let Some(expected_fmt) = declared_layer_format(declared)
                    && expected_fmt != sniffed
                {
                    return Err(invalid(format!(
                        "OCI layer {digest} declares mediaType {declared} ({}) but its magic bytes are {}",
                        expected_fmt.name(),
                        sniffed.name()
                    )));
                }
            }
            layers.push(Layer::new(digest, size, format_media_type(sniffed).to_owned()));
        }
        store.check_diff_ids_with(&candidate.config, &layers, &|| false)?;
        let name = candidate.tag.unwrap_or_else(|| candidate.config_digest.clone());
        loaded.push(from_config(name, &candidate.config_digest, &candidate.config, layers));
    }
    Ok(loaded)
}

/// Holds every blob `images` name ([`Store::pin`]) and checks each is
/// there, for a save or a push: an image removed while it is still being
/// sent (another client's `rmi` of it or of an image sharing its blobs, a
/// slow reader) must not lose a blob under it. Pinned first, then checked,
/// so a removal in between is seen. A caller that streams calls this before
/// it starts, so a missing blob is an error reply, not a cut archive.
pub fn hold(store: &Store, images: &[Image]) -> io::Result<Vec<crate::store::Pin>> {
    hold_with_pack(store, images, false)
}

/// As [`hold`], permitting missing host layer blobs when `allow_evicted_layers`
/// is true and `Layer.diff_id` is recorded (the layer lives in the guest VM
/// and will be packed on demand). Config blobs must still exist on the host.
pub fn hold_with_pack(
    store: &Store,
    images: &[Image],
    allow_evicted_layers: bool,
) -> io::Result<Vec<crate::store::Pin>> {
    let mut pins = Vec::new();
    for i in images {
        pins.push(store.pin(&i.config_digest));
        if !store.verified_blob_path(&i.config_digest)?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("not found: blob {} of {}", i.config_digest, i.name),
            ));
        }
        for l in &i.layers {
            pins.push(store.pin(&l.digest));
            let present = match store.verified_blob_path(&l.digest) {
                Ok(p) => p.is_file(),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                    ) =>
                {
                    false
                }
                Err(e) => return Err(e),
            };
            if !present && !(allow_evicted_layers && l.diff_id.is_some()) {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("not found: blob {} of {}", l.digest, i.name),
                ));
            }
        }
    }
    Ok(pins)
}

/// Writes `images` as one archive `docker load` reads back.
pub fn save(store: &Store, images: &[Image], out: impl Write) -> io::Result<()> {
    prepare_save(store, images)?.write(out)
}

/// Writes `images` as one archive `docker load` reads back, reconstructing
/// evicted layer blobs via `pack` when absent from host `blobs/sha256/` and
/// coherently rewriting `config.rootfs.diff_ids` + `config_digest` +
/// `manifest.json` so `docker save -> docker load` passes strict `diff_id`
/// verification.
pub fn save_with_pack(
    store: &Store,
    images: &[Image],
    out: impl Write,
    pack: Option<crate::compress::PackLayerFn<'_>>,
) -> io::Result<()> {
    prepare_save_with_pack(store, images, pack.is_some())?.write_with_pack(out, pack)
}

#[derive(Debug)]
pub struct PreparedSave<'a> {
    stage: crate::store::ArchiveStage,
    images: &'a [Image],
}

/// Resolve every blob before the HTTP response starts streaming.
pub fn prepare_save<'a>(store: &Store, images: &'a [Image]) -> io::Result<PreparedSave<'a>> {
    Ok(PreparedSave { stage: store.snapshot_blobs(images)?, images })
}

/// As [`prepare_save`]; with `allow_evicted_layers`, a layer with no host
/// blob but a recorded `Layer.diff_id` (it lives in the guest VM) is left
/// out of the snapshot for [`PreparedSave::write_with_pack`] to pack.
pub fn prepare_save_with_pack<'a>(
    store: &Store,
    images: &'a [Image],
    allow_evicted_layers: bool,
) -> io::Result<PreparedSave<'a>> {
    if !allow_evicted_layers {
        return prepare_save(store, images);
    }
    let _held = hold_with_pack(store, images, true)?;
    let on_host: Vec<Image> = images
        .iter()
        .map(|i| {
            let mut i = i.clone();
            i.layers.retain(|l| l.diff_id.is_none() || store.blob_path(&l.digest).is_ok_and(|p| p.is_file()));
            i
        })
        .collect();
    Ok(PreparedSave { stage: store.snapshot_blobs(&on_host)?, images })
}

impl PreparedSave<'_> {
    pub fn write(self, out: impl Write) -> io::Result<()> {
        write_archive(&self.stage.0, self.images, out, None)
    }

    /// As [`PreparedSave::write`], packing evicted layers through `pack`.
    pub fn write_with_pack(self, out: impl Write, pack: Option<crate::compress::PackLayerFn<'_>>) -> io::Result<()> {
        write_archive(&self.stage.0, self.images, out, pack)
    }
}

fn write_archive(
    store: &Store,
    images: &[Image],
    out: impl Write,
    pack: Option<crate::compress::PackLayerFn<'_>>,
) -> io::Result<()> {
    let mut tar = tar::Builder::new(out);
    let mut written: Vec<String> = Vec::new();
    let mut manifest = Vec::new();
    // Images that share a config are one entry with several tags.
    let mut by_config: Vec<(&Image, Vec<String>)> = Vec::new();
    for i in images {
        let tag = i.repo_tag().map(tagged);
        match by_config.iter_mut().find(|(first, _)| first.config_digest == i.config_digest) {
            Some((_, tags)) => {
                if let Some(tag) = tag && !tags.contains(&tag) {
                    tags.push(tag);
                }
            }
            None => by_config.push((i, tag.into_iter().collect())),
        }
    }
    // Store digest -> the layer as saved (its digest, size and media type;
    // `diff_id` set only when it was rebuilt from the guest).
    let mut sent: HashMap<String, Layer> = HashMap::new();
    let mut index = Vec::new();
    let blob = |d: &str| format!("blobs/sha256/{}", d.strip_prefix("sha256:").unwrap_or(d));
    let tar_header = |size: u64| {
        let mut h = tar::Header::new_ustar();
        h.set_size(size);
        h.set_mode(0o644);
        h.set_mtime(0);
        h.set_entry_type(tar::EntryType::Regular);
        h
    };
    let append_file = |tar: &mut tar::Builder<_>, name: String, path: &std::path::Path| -> io::Result<()> {
        let mut f = std::fs::File::open(path)?;
        let h = tar_header(f.metadata()?.len());
        tar.append_data(&mut h.clone(), name, &mut f)
    };
    let append_bytes = |tar: &mut tar::Builder<_>, name: String, bytes: &[u8]| -> io::Result<()> {
        let mut h = tar_header(bytes.len() as u64);
        tar.append_data(&mut h, name, bytes)
    };
    for (image, tags) in &by_config {
        // Process layers first so any repacked `diff_id` is known before writing the config blob.
        for l in &image.layers {
            if sent.contains_key(&l.digest) {
                continue;
            }
            let host_present = match store.verified_blob_path(&l.digest) {
                Ok(p) => p.is_file(),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                    ) =>
                {
                    false
                }
                Err(e) => return Err(e),
            };
            if host_present {
                let out = crate::compress::outgoing(store, l)?;
                if !written.contains(&out.layer.digest) {
                    append_file(&mut tar, blob(&out.layer.digest), &out.path)?;
                    written.push(out.layer.digest.clone());
                }
                let mut saved = out.layer.clone();
                saved.diff_id = None;
                sent.insert(l.digest.clone(), saved);
            } else if let Some(pack_fn) = pack
                && l.diff_id.is_some()
            {
                let out = crate::compress::outgoing_packed_gzip(store, &l.digest, pack_fn)?;
                if !written.contains(&out.layer.digest) {
                    append_file(&mut tar, blob(&out.layer.digest), &out.path)?;
                    written.push(out.layer.digest.clone());
                }
                sent.insert(l.digest.clone(), out.layer.clone());
            } else {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("not found: blob {} of {}", l.digest, image.name),
                ));
            }
        }

        let replacements: Vec<Option<String>> = image
            .layers
            .iter()
            .map(|l| sent[&l.digest].diff_id.clone())
            .collect();
        let rewritten = if replacements.iter().any(Option::is_some) {
            let orig_cfg = store.read_config(&image.config_digest)?;
            crate::diffid::rewrite_config_if_changed(&orig_cfg, &replacements)?
        } else {
            None
        };
        let (cfg_digest, cfg_size) = if let Some((new_digest, new_bytes)) = rewritten {
            if !written.contains(&new_digest) {
                append_bytes(&mut tar, blob(&new_digest), &new_bytes)?;
                written.push(new_digest.clone());
            }
            (new_digest, new_bytes.len() as u64)
        } else {
            let path = store.verified_blob_path(&image.config_digest)?;
            if !written.contains(&image.config_digest) {
                append_file(&mut tar, blob(&image.config_digest), &path)?;
                written.push(image.config_digest.clone());
            }
            (image.config_digest.clone(), std::fs::metadata(&path)?.len())
        };
        let saved: Vec<&Layer> = image.layers.iter().map(|l| &sent[&l.digest]).collect();

        // The OCI layout Docker 25 and later write beside manifest.json: the
        // registry's own manifest when the image is saved as pulled, so its
        // digest is the one the registry gave, else one made for it.
        let as_pulled = cfg_digest == image.config_digest && image.layers.iter().zip(&saved).all(|(l, s)| l.digest == s.digest);
        let (manifest_bytes, manifest_type) = match image.repo_digest().filter(|_| as_pulled).and_then(|_| pulled_manifest(store, &image.digest)) {
            Some(found) => found,
            None => made_manifest(&cfg_digest, cfg_size, &saved)?,
        };
        let manifest_digest = crate::store::sha256_digest(&manifest_bytes);
        if !written.contains(&manifest_digest) {
            append_bytes(&mut tar, blob(&manifest_digest), &manifest_bytes)?;
            written.push(manifest_digest.clone());
        }
        let descriptor = json!({"mediaType": manifest_type, "digest": manifest_digest, "size": manifest_bytes.len()});
        if tags.is_empty() {
            index.push(descriptor.clone());
        }
        for t in tags.iter() {
            let mut d = descriptor.clone();
            if let Ok(r) = crate::Reference::parse(t) {
                d["annotations"] = json!({"io.containerd.image.name": r.full(), "org.opencontainers.image.ref.name": r.reference});
            }
            index.push(d);
        }

        manifest.push(json!({
            "Config": blob(&cfg_digest),
            "RepoTags": tags,
            "Layers": saved.iter().map(|s| blob(&s.digest)).collect::<Vec<_>>(),
        }));
    }
    let index = json!({"schemaVersion": 2, "mediaType": OCI_INDEX, "manifests": index});
    append_bytes(&mut tar, "index.json".to_owned(), &serde_json::to_vec(&index).map_err(io::Error::other)?)?;
    let bytes = serde_json::to_vec(&manifest).map_err(io::Error::other)?;
    append_bytes(&mut tar, "manifest.json".to_owned(), &bytes)?;
    append_bytes(&mut tar, "oci-layout".to_owned(), br#"{"imageLayoutVersion":"1.0.0"}"#)?;
    tar.into_inner()?.flush()
}

const OCI_INDEX: &str = "application/vnd.oci.image.index.v1+json";
const OCI_MANIFEST: &str = "application/vnd.oci.image.manifest.v1+json";

/// The manifest a pull kept for the image, and its media type, when it is a
/// single-platform manifest still in the store.
fn pulled_manifest(store: &Store, digest: &str) -> Option<(Vec<u8>, String)> {
    let bytes = store.read_config(digest).ok()?;
    let doc: Value = serde_json::from_slice(&bytes).ok()?;
    if !(doc["config"].is_object() && doc["layers"].is_array()) {
        return None;
    }
    let media_type = doc["mediaType"].as_str().unwrap_or(OCI_MANIFEST).to_owned();
    Some((bytes, media_type))
}

/// An OCI manifest for a config and the layers as saved, Docker's layer
/// media types given their OCI names.
fn made_manifest(config: &str, config_size: u64, layers: &[&Layer]) -> io::Result<(Vec<u8>, String)> {
    let oci_layer = |t: &str| match t {
        "application/vnd.docker.image.rootfs.diff.tar.gzip" => "application/vnd.oci.image.layer.v1.tar+gzip".to_owned(),
        "application/vnd.docker.image.rootfs.diff.tar" => "application/vnd.oci.image.layer.v1.tar".to_owned(),
        other => other.to_owned(),
    };
    let doc = json!({
        "schemaVersion": 2,
        "mediaType": OCI_MANIFEST,
        "config": {"mediaType": "application/vnd.oci.image.config.v1+json", "digest": config, "size": config_size},
        "layers": layers.iter().map(|l| json!({"mediaType": oci_layer(&l.media_type), "digest": l.digest, "size": l.size})).collect::<Vec<_>>(),
    });
    Ok((serde_json::to_vec(&doc).map_err(io::Error::other)?, OCI_MANIFEST.to_owned()))
}

/// `alpine` → `alpine:latest`, as RepoTags spell it.
fn tagged(name: &str) -> String {
    let last = name.rsplit('/').next().unwrap_or(name);
    if last.contains(':') { name.to_owned() } else { format!("{name}:latest") }
}

fn declared_layer_format(media_type: &str) -> Option<crate::diffid::LayerFormat> {
    if media_type.ends_with("+gzip") || media_type.ends_with(".gzip") {
        Some(crate::diffid::LayerFormat::Gzip)
    } else if media_type.ends_with("+zstd") || media_type.ends_with(".zstd") {
        Some(crate::diffid::LayerFormat::Zstd)
    } else if media_type.ends_with(".tar") {
        Some(crate::diffid::LayerFormat::Tar)
    } else {
        None
    }
}

fn format_media_type(format: crate::diffid::LayerFormat) -> &'static str {
    match format {
        crate::diffid::LayerFormat::Gzip => "application/vnd.oci.image.layer.v1.tar+gzip",
        crate::diffid::LayerFormat::Zstd => "application/vnd.oci.image.layer.v1.tar+zstd",
        crate::diffid::LayerFormat::Tar => "application/vnd.oci.image.layer.v1.tar",
    }
}

/// What kind of tar a layer file is, from its first bytes.
pub fn layer_media_type(path: &std::path::Path) -> io::Result<&'static str> {
    media_type_of(path)
}

pub fn media_type_of(path: &std::path::Path) -> io::Result<&'static str> {
    Ok(format_media_type(crate::diffid::sniff(path)?))
}

/// An image record from its config JSON.
pub fn from_config(name: String, config_digest: &str, config: &Value, layers: Vec<Layer>) -> Image {
    let c = config.get("config").filter(|v| v.is_object()).unwrap_or(&config["Config"]);
    let strings = |v: &Value| v.as_array().map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap_or_default();
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let strings_map = |v: &Value| {
        v.as_object()
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                    .collect()
            })
            .unwrap_or_default()
    };
    let os = config["os"].as_str().unwrap_or("linux");
    // A config that names no architecture was made for this machine.
    let host = crate::registry::Platform::host_linux();
    let arch = config["architecture"].as_str().unwrap_or(&host.architecture);
    Image { mirror: None,
        name,
        // Loaded images have no registry manifest; the config names them.
        digest: config_digest.to_owned(),
        index_digest: None,
        local_tag: true,
        config_digest: config_digest.to_owned(),
        size: layers.iter().map(|l| l.size).sum(),
        layers,
        platform: format!("{os}/{arch}"),
        created: text(&config["created"]),
        pulled_at: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        config: RunConfig {
            env: strings(&c["Env"]),
            entrypoint: strings(&c["Entrypoint"]),
            cmd: strings(&c["Cmd"]),
            working_dir: text(&c["WorkingDir"]),
            user: text(&c["User"]),
            labels: Some(strings_map(&c["Labels"])),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Single-entry boundary check: exactly MAX_IMAGE_UNPACK_BYTES is accepted
    /// and one byte over is refused.
    #[test]
    fn an_entry_larger_than_the_image_ceiling_is_refused() {
        assert!(entry_size_ok("layer.tar", MAX_IMAGE_UNPACK_BYTES, MAX_IMAGE_UNPACK_BYTES).is_ok());
        assert!(entry_size_ok("layer.tar", MAX_IMAGE_UNPACK_BYTES + 1, MAX_IMAGE_UNPACK_BYTES).is_err());
    }

    fn count_files(dir: &std::path::Path) -> usize {
        std::fs::read_dir(dir).map(|it| it.filter_map(Result::ok).count()).unwrap_or(0)
    }

    fn tar_with_entries(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut tb = tar::Builder::new(Vec::new());
        for (name, data) in entries {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            tb.append_data(&mut h, name, *data).unwrap();
        }
        tb.into_inner().unwrap()
    }

    #[test]
    fn load_refuses_multi_entry_cumulative_bomb_and_cleans_up() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        // 4 entries of 20 KiB each: every entry fits under a 64 KiB cap alone,
        // but their cumulative size (80 KiB) exceeds the 64 KiB cap.
        let chunk = vec![0x41u8; 20 * 1024];
        let raw = tar_with_entries(&[("a.tar", &chunk), ("b.tar", &chunk), ("c.tar", &chunk), ("d.tar", &chunk)]);
        let err = load_platforms_capped(&store, io::Cursor::new(&raw), &[], 64 * 1024, MAX_ARCHIVE_ENTRIES).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(err.to_string().contains("limit"), "{err}");
        assert_eq!(count_files(&dir.join("blobs/sha256")), 0, "ingested blobs must be cleaned up on rejection");
        assert_eq!(count_files(&dir.join("tmp")), 0, "temp ingest files must be cleaned up on rejection");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_refuses_gzip_zip_bomb_and_cleans_up() {
        use flate2::Compression;
        use flate2::read::MultiGzDecoder;
        use flate2::write::GzEncoder;

        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        // A 512 KiB zero-filled tar compresses to ~1 KiB of gzip.
        let big = vec![0u8; 256 * 1024];
        let raw = tar_with_entries(&[("bomb1.tar", &big), ("bomb2.tar", &big)]);
        let mut gz = GzEncoder::new(Vec::new(), Compression::best());
        gz.write_all(&raw).unwrap();
        let compressed = gz.finish().unwrap();
        assert!(compressed.len() < 4096, "expected high compression ratio, got {} bytes", compressed.len());

        let err = load_platforms_capped(&store, MultiGzDecoder::new(io::Cursor::new(&compressed)), &[], 64 * 1024, MAX_ARCHIVE_ENTRIES).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(err.to_string().contains("limit") || err.to_string().contains("at most"), "{err}");
        assert_eq!(count_files(&dir.join("blobs/sha256")), 0, "gzip bomb must leave no blobs");
        assert_eq!(count_files(&dir.join("tmp")), 0, "gzip bomb must leave no temp files");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_refuses_entry_count_flood_and_cleans_up() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let names: Vec<String> = (0..40).map(|i| format!("f{i}.bin")).collect();
        let entries: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), b"x".as_slice())).collect();
        let raw = tar_with_entries(&entries);
        let err = load_platforms_capped(&store, io::Cursor::new(&raw), &[], 1024 * 1024, 16).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(err.to_string().contains("more than 16 entries"), "{err}");
        assert_eq!(count_files(&dir.join("blobs/sha256")), 0, "entry flood must leave no blobs");
        assert_eq!(count_files(&dir.join("tmp")), 0, "entry flood must leave no temp files");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bounded_reader_allows_exact_limit_and_refuses_one_byte_over() {
        let mut ok_reader = BoundedReader::new(io::Cursor::new(vec![7u8; 1024]), 1024);
        let mut out = Vec::new();
        ok_reader.read_to_end(&mut out).unwrap();
        assert_eq!(out.len(), 1024);

        let mut bad_reader = BoundedReader::new(io::Cursor::new(vec![7u8; 1025]), 1024);
        let mut out = Vec::new();
        let err = bad_reader.read_to_end(&mut out).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(out.len() <= 1024, "must never read past the byte limit");
    }

    fn scratch() -> std::path::PathBuf {
        // Tests run in parallel: each gets its own directory.
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("asagiri-archive-test-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn rootfs() -> Vec<u8> {
        let mut tar = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_ustar();
        header.set_size(5);
        header.set_mode(0o755);
        header.set_mtime(0);
        tar.append_data(&mut header, "hello", b"hello".as_slice()).unwrap();
        tar.into_inner().unwrap()
    }

    fn saved_manifest(store: &Store, images: &[Image]) -> Value {
        let mut bytes = Vec::new();
        save(store, images, &mut bytes).unwrap();
        let mut tar = tar::Archive::new(bytes.as_slice());
        for entry in tar.entries().unwrap() {
            let entry = entry.unwrap();
            if entry.path().unwrap() == std::path::Path::new("manifest.json") {
                return serde_json::from_reader(entry).unwrap();
            }
        }
        panic!("saved archive has no manifest");
    }

    #[test]
    fn saved_digest_references_are_untagged() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let image = import(&store, Some("demo:1".into()), json!({}), rootfs().as_slice()).unwrap();
        for name in [image.config_digest.clone(), format!("demo@sha256:{}", "a".repeat(64)),
            format!("localhost:5000/team/demo:1@sha256:{}", "b".repeat(64))] {
            let selected = Image { name, ..image.clone() };
            let manifest = saved_manifest(&store, std::slice::from_ref(&selected));
            assert_eq!(manifest[0]["RepoTags"], json!([]));
            let mut archive = Vec::new();
            save(&store, &[selected], &mut archive).unwrap();
            let loaded = load(&store, archive.as_slice()).unwrap();
            assert_eq!(loaded[0].name, image.config_digest);
            assert_eq!(loaded[0].config_digest, image.config_digest);
            assert_eq!(loaded[0].layers[0].digest, image.layers[0].digest);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saved_alias_groups_exclude_digest_references_and_ids_in_any_order() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let image = import(&store, Some("demo:1".into()), json!({}), rootfs().as_slice()).unwrap();
        let mut selected: Vec<Image> = [
            image.config_digest.clone(), format!("demo@sha256:{}", "a".repeat(64)),
            "demo:1".into(), "localhost:5000/team/demo".into(), "demo:1".into(),
        ].into_iter().map(|name| Image { name, ..image.clone() }).collect();
        for _ in 0..selected.len() {
            let manifest = saved_manifest(&store, &selected);
            assert_eq!(manifest.as_array().unwrap().len(), 1);
            let mut tags: Vec<&str> = manifest[0]["RepoTags"].as_array().unwrap()
                .iter().map(|tag| tag.as_str().unwrap()).collect();
            tags.sort_unstable();
            assert_eq!(tags, ["demo:1", "localhost:5000/team/demo:latest"]);
            selected.rotate_left(1);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rootfs_import_records_a_layer_and_round_trips_through_save() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let bytes = rootfs();
        let config = json!({"os": "linux", "architecture": "arm64", "created": "2026-01-01T00:00:00Z",
            "config": {"Cmd": ["/hello"], "Env": ["A=1"], "WorkingDir": "/work", "User": "1000"}});
        let image = import(&store, Some("imported:1".into()), config.clone(), bytes.as_slice()).unwrap();
        assert_eq!(image.platform, "linux/arm64");
        assert_eq!(image.config.cmd, ["/hello"]);
        assert_eq!(image.config.env, ["A=1"]);
        assert_eq!(image.config.working_dir, "/work");
        assert_eq!(image.config.user, "1000");
        assert_eq!(image.layers[0].digest, crate::store::sha256_digest(&bytes));
        assert_eq!(std::fs::read(store.blob_path(&image.layers[0].digest).unwrap()).unwrap(), bytes);
        let config: Value = serde_json::from_slice(&store.read_config(&image.config_digest).unwrap()).unwrap();
        assert_eq!(config["rootfs"]["diff_ids"][0], image.layers[0].digest);
        let mut saved = Vec::new();
        save(&store, &[image.clone()], &mut saved).unwrap();
        let other = Store::open(dir.join("other")).unwrap();
        assert_eq!(load(&other, saved.as_slice()).unwrap()[0].config_digest, image.config_digest);
        let untagged = import(&store, None, config, bytes.as_slice()).unwrap();
        assert_eq!(untagged.name, untagged.config_digest);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_bad_rootfs_import_publishes_nothing() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        for bytes in [Vec::new(), vec![b'x'; 512], rootfs()[..514].to_vec()] {
            assert!(import(&store, Some("broken:1".into()), json!({}), bytes.as_slice()).is_err());
            assert!(store.images().unwrap().is_empty());
            assert_eq!(std::fs::read_dir(dir.join("blobs/sha256")).unwrap().count(), 0);
            assert_eq!(std::fs::read_dir(dir.join("tmp")).unwrap().count(), 0);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_rootfs_import_over_the_cap_is_refused_and_publishes_nothing() {
        use flate2::Compression;
        use flate2::read::MultiGzDecoder;
        use flate2::write::GzEncoder;

        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let big = vec![0u8; 256 * 1024];
        let mut gz = GzEncoder::new(Vec::new(), Compression::best());
        gz.write_all(&tar_with_entries(&[("big", &big)])).unwrap();
        let compressed = gz.finish().unwrap();
        let err = import_capped(&store, Some("bomb:1".into()), json!({}), MultiGzDecoder::new(compressed.as_slice()), 64 * 1024).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(err.to_string().contains("limit"), "{err}");
        assert!(store.images().unwrap().is_empty());
        assert_eq!(count_files(&dir.join("blobs/sha256")), 0);
        assert_eq!(count_files(&dir.join("tmp")), 0);
        // The same archive under a cap it fits is imported.
        let rootfs = rootfs();
        assert!(import_capped(&store, Some("fits:1".into()), json!({}), rootfs.as_slice(), rootfs.len() as u64).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn add_file(b: &mut tar::Builder<Vec<u8>>, name: &str, data: &[u8]) {
        let mut h = tar::Header::new_ustar();
        h.set_size(data.len() as u64);
        h.set_mode(0o644);
        h.set_entry_type(tar::EntryType::Regular);
        b.append_data(&mut h, name, data).unwrap();
    }

    fn put(store: &Store, data: &[u8]) -> (String, u64) {
        let mut w = store.ingest().unwrap();
        w.write_all(data).unwrap();
        w.finish().unwrap()
    }

    fn add_blob(b: &mut tar::Builder<Vec<u8>>, store: &Store, digest: &str) {
        let hex = digest.strip_prefix("sha256:").unwrap();
        add_file(b, &format!("blobs/sha256/{hex}"), &std::fs::read(store.blob_path(digest).unwrap()).unwrap());
    }

    /// One image manifest and its config/layer blobs, in `b`. Returns the
    /// descriptor an OCI index would use to point at it.
    fn add_image_with_layer(b: &mut tar::Builder<Vec<u8>>, store: &Store, arch: &str, layer: &[u8], diff_id: &str, media_type: &str) -> Value {
        add_image_variant_with_layer(b, store, arch, None, layer, diff_id, media_type)
    }

    fn add_image(b: &mut tar::Builder<Vec<u8>>, store: &Store, arch: &str) -> Value {
        add_image_variant(b, store, arch, None)
    }

    fn add_image_variant(b: &mut tar::Builder<Vec<u8>>, store: &Store, arch: &str, variant: Option<&str>) -> Value {
        let mut layer = tar::Builder::new(Vec::new());
        add_file(&mut layer, "etc/hi", b"hi");
        let layer = layer.into_inner().unwrap();
        let diff_id = crate::store::sha256_digest(&layer);
        add_image_variant_with_layer(b, store, arch, variant, &layer, &diff_id, "application/vnd.oci.image.layer.v1.tar")
    }

    fn add_image_variant_with_layer(
        b: &mut tar::Builder<Vec<u8>>,
        store: &Store,
        arch: &str,
        variant: Option<&str>,
        layer: &[u8],
        diff_id: &str,
        media_type: &str,
    ) -> Value {
        let mut config = json!({
            "architecture": arch, "os": "linux", "created": "2026-01-01T00:00:00Z",
            "config": {"Cmd": ["echo", "hi"], "Env": ["A=1"]}, "rootfs": {"type": "layers", "diff_ids": [diff_id]},
        });
        if let Some(variant) = variant {
            config["variant"] = json!(variant);
        }
        let config = serde_json::to_vec(&config).unwrap();
        let (config_digest, config_size) = put(store, &config);
        let (layer_digest, layer_size) = put(store, layer);
        let manifest = serde_json::to_vec(&json!({
            "schemaVersion": 2,
            "config": {"mediaType": "application/vnd.oci.image.config.v1+json", "digest": config_digest, "size": config_size},
            "layers": [{"mediaType": media_type, "digest": layer_digest, "size": layer_size}],
        }))
        .unwrap();
        let (digest, size) = put(store, &manifest);
        for d in [&config_digest, &layer_digest, &digest] {
            add_blob(b, store, d);
        }
        json!({
            "mediaType": "application/vnd.oci.image.manifest.v1+json", "digest": digest, "size": size,
            "platform": {"os": "linux", "architecture": arch},
        })
    }

    fn add_index(b: &mut tar::Builder<Vec<u8>>, descriptors: Vec<Value>) {
        add_file(b, "oci-layout", br#"{"imageLayoutVersion":"1.0.0"}"#);
        add_file(b, "index.json", &serde_json::to_vec(&json!({"schemaVersion": 2, "manifests": descriptors})).unwrap());
    }

    #[test]
    fn prefers_host_for_the_same_root_tag_and_skips_unknown_media_types() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let mut tar = tar::Builder::new(Vec::new());
        let host = Platform::host_linux();
        let foreign = if host.architecture == "amd64" { "arm64" } else { "amd64" };
        let mut native = add_image(&mut tar, &store, &host.architecture);
        native["annotations"] = json!({"io.containerd.image.name": "demo/root:1"});
        let mut other = add_image(&mut tar, &store, foreign);
        other["annotations"] = json!({"org.opencontainers.image.ref.name": "docker.io/demo/root:1"});
        let mut different_tag = other.clone();
        different_tag["annotations"] = json!({"io.containerd.image.name": "demo/foreign:1"});
        let (digest, size) = put(&store, b"<auxiliary/>");
        add_blob(&mut tar, &store, &digest);
        add_index(&mut tar, vec![native, other, different_tag, json!({
            "mediaType": "application/xml", "digest": digest, "size": size
        })]);

        let target = Store::open(dir.join("target")).unwrap();
        let bytes = tar.into_inner().unwrap();
        assert_eq!(load(&target, bytes.as_slice()).unwrap().len(), 2);
        assert_eq!(target.find("demo/root:1").unwrap().unwrap().platform, host.to_string());
        assert_eq!(target.find("demo/foreign:1").unwrap().unwrap().platform, format!("linux/{foreign}"));
        assert!(!target.blob_path(&digest).unwrap().exists());
        assert_eq!(std::fs::read_dir(target.root().join("tmp")).unwrap().count(), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn parallel_oci_loads_keep_each_selected_variants_blobs() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let mut tar = tar::Builder::new(Vec::new());
        let mut v7 = add_image_variant(&mut tar, &store, "arm", Some("v7"));
        let mut v6 = add_image_variant(&mut tar, &store, "arm", Some("v6"));
        v7["annotations"] = json!({"io.containerd.image.name": "demo/arm:1"});
        v6["annotations"] = v7["annotations"].clone();
        add_index(&mut tar, vec![v7, v6]);
        let bytes = tar.into_inner().unwrap();

        struct Rendezvous<'a> {
            input: &'a [u8],
            barrier: Option<&'a std::sync::Barrier>,
        }
        impl Read for Rendezvous<'_> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                let count = self.input.read(buf)?;
                if count == 0 && let Some(barrier) = self.barrier.take() {
                    barrier.wait();
                }
                Ok(count)
            }
        }
        let target = Store::open(dir.join("target")).unwrap();
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let (target, barrier, bytes) = (&target, &barrier, bytes.as_slice());
            let loads = ["v7", "v6"].map(|variant| scope.spawn(move || {
                let requested = Platform::parse(&format!("linux/arm/{variant}")).unwrap();
                let upload = Rendezvous { input: bytes, barrier: Some(barrier) };
                let images = load_with_platform(target, upload, Some(&requested)).unwrap();
                assert_eq!(images.len(), 1);
                (variant, images.into_iter().next().unwrap())
            }));
            for loaded in loads {
                let (variant, image) = loaded.join().unwrap();
                let config: Value = serde_json::from_slice(&target.read_config(&image.config_digest).unwrap()).unwrap();
                assert_eq!(config["variant"], variant);
                assert!(target.find(&image.config_digest).unwrap().is_some());
                for layer in image.layers {
                    assert!(target.has_blob(&layer.digest, layer.size));
                }
            }
        });
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn classic_archive_load_filters_the_requested_variant() {
        let dir = scratch();
        let target = Store::open(&dir).unwrap();
        let mut tar = tar::Builder::new(Vec::new());
        add_file(&mut tar, "v6.json", br#"{"os":"linux","architecture":"arm","variant":"v6","rootfs":{"type":"layers","diff_ids":[]}}"#);
        add_file(&mut tar, "v7.json", br#"{"os":"linux","architecture":"arm","variant":"v7","rootfs":{"type":"layers","diff_ids":[]}}"#);
        add_file(&mut tar, "manifest.json", br#"[
            {"Config":"v6.json","RepoTags":["demo/v6:1"],"Layers":[]},
            {"Config":"v7.json","RepoTags":["demo/v7:1"],"Layers":[]}
        ]"#);
        let archive = tar.into_inner().unwrap();
        let absent = Platform::parse("linux/arm/v5").unwrap();
        assert!(load_with_platform(&target, archive.as_slice(), Some(&absent)).unwrap_err().to_string().contains("linux/arm/v5"));
        assert!(target.images().unwrap().is_empty());
        assert_eq!(std::fs::read_dir(target.root().join("blobs/sha256")).unwrap().count(), 0);
        let platform = Platform::parse("linux/arm/v7").unwrap();
        let images = load_with_platform(&target, archive.as_slice(), Some(&platform)).unwrap();
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].name, "demo/v7:1");
        assert!(target.find("demo/v6:1").unwrap().is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn loads_an_oci_layout_archive() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let mut b = tar::Builder::new(Vec::new());
        let mut d = add_image(&mut b, &store, "arm64");
        d["annotations"] = json!({"org.opencontainers.image.ref.name": "demo/oci:1"});
        add_index(&mut b, vec![d]);
        let bytes = b.into_inner().unwrap();

        let other = Store::open(dir.join("other")).unwrap();
        let images = load(&other, bytes.as_slice()).unwrap();
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].name, "demo/oci:1");
        assert_eq!(images[0].platform, "linux/arm64");
        assert_eq!(images[0].config.cmd, ["echo", "hi"]);
        assert_eq!(images[0].config.env, ["A=1"]);
        assert_eq!(images[0].layers.len(), 1);
        assert!(images[0].layers[0].media_type.ends_with("tar"));
        assert_eq!(other.find("demo/oci:1").unwrap().unwrap().config_digest, images[0].config_digest);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn loads_oci_archive_with_containerd_image_name_over_tag_only_ref_name() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let mut b = tar::Builder::new(Vec::new());
        // BuildKit/containerd writes full ref in io.containerd.image.name and only the tag in ref.name.
        let mut d = add_image(&mut b, &store, "amd64");
        d["annotations"] = json!({
            "io.containerd.image.name": "docker.io/asagiri-test/oci:1",
            "org.opencontainers.image.ref.name": "1",
        });
        add_index(&mut b, vec![d]);
        let bytes = b.into_inner().unwrap();

        let other = Store::open(dir.join("other")).unwrap();
        let images = load(&other, bytes.as_slice()).unwrap();
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].name, "asagiri-test/oci:1");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn repeated_oci_load_links_the_cached_layer_while_reading() {
        use std::os::unix::fs::MetadataExt;

        struct ObserveLayer<'a> {
            input: &'a [u8],
            layer: std::path::PathBuf,
            linked: bool,
        }
        impl Read for ObserveLayer<'_> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                self.linked |= std::fs::metadata(&self.layer)?.nlink() > 1;
                self.input.read(buf)
            }
        }

        let dir = scratch();
        let source = Store::open(dir.join("source")).unwrap();
        let target = Store::open(dir.join("target")).unwrap();
        let mut builder = tar::Builder::new(Vec::new());
        let descriptor = add_image(&mut builder, &source, "arm64");
        add_index(&mut builder, vec![descriptor]);
        let archive = builder.into_inner().unwrap();
        let first = load(&target, archive.as_slice()).unwrap();
        let layer = target.blob_path(&first[0].layers[0].digest).unwrap();
        let mut reader = ObserveLayer { input: &archive, layer, linked: false };
        let second = load(&target, &mut reader).unwrap();
        assert!(reader.linked);
        assert_eq!(std::fs::metadata(&reader.layer).unwrap().nlink(), 1);
        assert_eq!(second[0].config_digest, first[0].config_digest);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn loads_an_untagged_oci_image_by_id() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let mut b = tar::Builder::new(Vec::new());
        let d = add_image(&mut b, &store, "arm64");
        let mut d_empty = add_image(&mut b, &store, "amd64");
        d_empty["annotations"] = json!({"org.opencontainers.image.ref.name": ""});
        // Two distinct untagged descriptors would prefer host; test a single untagged one alone.
        add_index(&mut b, vec![d]);
        let bytes = b.into_inner().unwrap();

        let other = Store::open(dir.join("other")).unwrap();
        let images = load(&other, bytes.as_slice()).unwrap();
        assert_eq!(images.len(), 1);
        assert!(images[0].name.starts_with("sha256:"));
        assert_eq!(images[0].name, images[0].config_digest);

        let mut b2 = tar::Builder::new(Vec::new());
        let mut d_empty2 = add_image(&mut b2, &store, "amd64");
        d_empty2["annotations"] = json!({"org.opencontainers.image.ref.name": ""});
        add_index(&mut b2, vec![d_empty2]);
        let other2 = Store::open(dir.join("other2")).unwrap();
        let images2 = load(&other2, b2.into_inner().unwrap().as_slice()).unwrap();
        assert_eq!(images2.len(), 1);
        assert!(images2[0].name.starts_with("sha256:"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn loads_oci_layers_with_gzip_zstd_and_uncompressed() {
        use crate::diffid::testing::{gzip, layer_tar, sha256, skippable, zstd};
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let (t1, t2, t3) = (layer_tar("a", b"plain"), layer_tar("b", b"gzipped"), layer_tar("c", &[b'z'; 8192]));
        let (t3_a, t3_b) = t3.split_at(1024);
        let multi_zstd = [skippable(b"hdr"), zstd(t3_a), zstd(t3_b), skippable(b"toc")].concat();
        let config = serde_json::to_vec(&json!({
            "architecture": "amd64", "os": "linux", "created": "2026-01-01T00:00:00Z",
            "config": {"Cmd": ["true"]}, "rootfs": {"type": "layers", "diff_ids": [sha256(&t1), sha256(&t2), sha256(&t3)]},
        }))
        .unwrap();
        let (cfg, cfg_sz) = put(&store, &config);
        let (raw, raw_sz) = put(&store, &t1);
        let (gz, gz_sz) = put(&store, &gzip(&t2));
        let (zst, zst_sz) = put(&store, &multi_zstd);
        let manifest = serde_json::to_vec(&json!({
            "schemaVersion": 2,
            "config": {"mediaType": "application/vnd.oci.image.config.v1+json", "digest": cfg, "size": cfg_sz},
            "layers": [
                {"mediaType": "application/vnd.oci.image.layer.v1.tar", "digest": raw, "size": raw_sz},
                {"mediaType": "application/vnd.oci.image.layer.v1.tar+gzip", "digest": gz, "size": gz_sz},
                {"mediaType": "application/vnd.oci.image.layer.v1.tar+zstd", "digest": zst, "size": zst_sz},
            ],
        }))
        .unwrap();
        let (man, man_sz) = put(&store, &manifest);
        let mut b = tar::Builder::new(Vec::new());
        for d in [&cfg, &raw, &gz, &zst, &man] {
            add_blob(&mut b, &store, d);
        }
        add_index(&mut b, vec![json!({
            "mediaType": "application/vnd.oci.image.manifest.v1+json",
            "digest": man, "size": man_sz,
            "annotations": {"org.opencontainers.image.ref.name": "demo/layers:1"},
        })]);

        let other = Store::open(dir.join("other")).unwrap();
        let loaded = load(&other, b.into_inner().unwrap().as_slice()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].layers[0].media_type, "application/vnd.oci.image.layer.v1.tar");
        assert_eq!(loaded[0].layers[1].media_type, "application/vnd.oci.image.layer.v1.tar+gzip");
        assert_eq!(loaded[0].layers[2].media_type, "application/vnd.oci.image.layer.v1.tar+zstd");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn picks_a_platform_from_a_nested_oci_index_and_skips_attestations() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let mut b = tar::Builder::new(Vec::new());
        let host = Platform::host_linux();
        let other_arch = if host.architecture == "amd64" { "arm64" } else { "amd64" };
        let host_d = add_image(&mut b, &store, &host.architecture);
        let other_d = add_image(&mut b, &store, other_arch);
        let att_d = json!({
            "mediaType": "application/vnd.oci.image.manifest.v1+json",
            "digest": format!("sha256:{}", "9".repeat(64)),
            "size": 123,
            "platform": {"os": "unknown", "architecture": "unknown"},
            "annotations": {"vnd.docker.reference.type": "attestation-manifest"},
        });
        let nested = serde_json::to_vec(&json!({"schemaVersion": 2, "manifests": [host_d, other_d, att_d]})).unwrap();
        let (nested_digest, nested_size) = put(&store, &nested);
        add_blob(&mut b, &store, &nested_digest);
        add_index(&mut b, vec![json!({
            "mediaType": "application/vnd.oci.image.index.v1+json", "digest": nested_digest, "size": nested_size,
            "annotations": {
                "io.containerd.image.name": "docker.io/demo/multi:1",
                "org.opencontainers.image.ref.name": "1",
            },
        })]);
        let bytes = b.into_inner().unwrap();

        // With no platform, this machine's entry wins.
        let native = Store::open(dir.join("native")).unwrap();
        let images = load(&native, bytes.as_slice()).unwrap();
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].name, "demo/multi:1");
        assert_eq!(images[0].platform, format!("linux/{}", host.architecture));

        // An explicit platform picks that entry instead.
        let foreign = Store::open(dir.join("foreign")).unwrap();
        let wanted = Platform { os: "linux".into(), architecture: other_arch.into(), variant: None };
        let images = load_with_platform(&foreign, bytes.as_slice(), Some(&wanted)).unwrap();
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].name, "demo/multi:1");
        assert_eq!(images[0].platform, format!("linux/{other_arch}"));

        // And a platform nobody carries is a clear error, not a silent load or attestation fallback.
        let missing = Store::open(dir.join("missing")).unwrap();
        let wanted = Platform { os: "linux".into(), architecture: "s390x".into(), variant: None };
        let err = load_with_platform(&missing, bytes.as_slice(), Some(&wanted)).unwrap_err();
        assert!(err.to_string().contains("linux/s390x"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn picks_host_from_flat_oci_index_and_keeps_distinct_tags() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let host = Platform::host_linux();
        let other_arch = if host.architecture == "amd64" { "arm64" } else { "amd64" };

        // Flat multi-arch index with same tag (and missing foreign blobs).
        let mut b = tar::Builder::new(Vec::new());
        let mut host_d = add_image(&mut b, &store, &host.architecture);
        host_d["annotations"] = json!({"org.opencontainers.image.ref.name": "demo/flat:1"});
        let other_d = json!({
            "mediaType": "application/vnd.oci.image.manifest.v1+json",
            "digest": format!("sha256:{}", "7".repeat(64)),
            "size": 99,
            "platform": {"os": "linux", "architecture": other_arch},
            "annotations": {"org.opencontainers.image.ref.name": "demo/flat:1"},
        });
        add_index(&mut b, vec![other_d, host_d]);
        let native = Store::open(dir.join("native")).unwrap();
        let images = load(&native, b.into_inner().unwrap().as_slice()).unwrap();
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].platform, format!("linux/{}", host.architecture));

        // Multiple distinct images in index.json all load.
        let mut b2 = tar::Builder::new(Vec::new());
        let mut a = add_image(&mut b2, &store, &host.architecture);
        a["annotations"] = json!({"org.opencontainers.image.ref.name": "demo/a:1"});
        let mut c = add_image(&mut b2, &store, other_arch);
        c["annotations"] = json!({"org.opencontainers.image.ref.name": "demo/b:1"});
        add_index(&mut b2, vec![a, c]);
        let multi = Store::open(dir.join("multi")).unwrap();
        let images = load(&multi, b2.into_inner().unwrap().as_slice()).unwrap();
        assert_eq!(images.len(), 2);
        assert_eq!(images[0].name, "demo/a:1");
        assert_eq!(images[1].name, "demo/b:1");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_a_damaged_or_traversal_oci_blob() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let mut b = tar::Builder::new(Vec::new());
        let mut d = add_image(&mut b, &store, "arm64");
        d["digest"] = json!(format!("sha256:{}", "0".repeat(64)));
        add_file(&mut b, &format!("blobs/sha256/{}", "0".repeat(64)), b"not that blob");
        add_index(&mut b, vec![d]);
        let bytes = b.into_inner().unwrap();

        let other = Store::open(dir.join("other")).unwrap();
        assert!(load(&other, bytes.as_slice()).unwrap_err().to_string().contains("damaged"));
        assert_eq!(std::fs::read_dir(dir.join("other/blobs/sha256")).unwrap().count(), 0);

        // Traversal and uppercase digests in index.json are rejected by digest_hex / lowercase check.
        for bad_digest in ["sha256:../../evil".to_owned(), format!("sha256:{}", "A".repeat(64))] {
            let mut b2 = tar::Builder::new(Vec::new());
            add_file(&mut b2, "evil", b"{}");
            add_index(&mut b2, vec![json!({
                "mediaType": "application/vnd.oci.image.manifest.v1+json",
                "digest": bad_digest,
                "size": 2,
            })]);
            let other2 = Store::open(dir.join("other2")).unwrap();
            let err = load(&other2, b2.into_inner().unwrap().as_slice()).unwrap_err();
            assert!(err.to_string().contains("invalid sha256 digest"), "{err}");
            let _ = std::fs::remove_dir_all(dir.join("other2"));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_a_wrong_oci_descriptor_size() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let mut archive = tar::Builder::new(Vec::new());
        let mut descriptor = add_image(&mut archive, &store, "arm64");
        descriptor["size"] = json!(descriptor["size"].as_u64().unwrap() + 1);
        add_index(&mut archive, vec![descriptor]);
        let bytes = archive.into_inner().unwrap();

        let target = Store::open(dir.join("target")).unwrap();
        let error = load(&target, bytes.as_slice()).unwrap_err();
        assert!(error.to_string().contains("incorrect descriptor size"), "{error}");
        assert!(target.images().unwrap().is_empty());
        assert_eq!(std::fs::read_dir(target.root().join("tmp")).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(target.root().join("blobs/sha256")).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_cyclic_oci_index_without_overflow() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let mut b = tar::Builder::new(Vec::new());
        let leaf = add_image(&mut b, &store, "amd64");
        let mut prev = leaf;
        for _ in 0..10 {
            let idx = serde_json::to_vec(&json!({"schemaVersion": 2, "manifests": [prev]})).unwrap();
            let (d, sz) = put(&store, &idx);
            add_blob(&mut b, &store, &d);
            prev = json!({"mediaType": "application/vnd.oci.image.index.v1+json", "digest": d, "size": sz});
        }
        add_index(&mut b, vec![prev]);
        let other = Store::open(dir.join("other")).unwrap();
        let err = load(&other, b.into_inner().unwrap().as_slice()).unwrap_err();
        assert!(err.to_string().contains("nested too deeply"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// An image removed while its save is still streaming (a slow client,
    /// another client's `rmi`): the archive still comes out whole, its
    /// blobs held until the save ends.
    #[test]
    fn a_save_keeps_its_blobs_while_the_image_is_removed() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let put = |bytes: &[u8]| {
            let mut w = store.ingest().unwrap();
            w.write_all(bytes).unwrap();
            w.finish().unwrap()
        };
        let (a, sa) = put(&[1u8; 4096]);
        let (b, sb) = put(&[2u8; 4096]);
        let config = json!({"os": "linux", "architecture": "amd64", "config": {}, "rootfs": {"type": "layers", "diff_ids": [&a, &b]}});
        let (cfg, _) = put(&serde_json::to_vec(&config).unwrap());
        let gz = "application/vnd.docker.image.rootfs.diff.tar.gzip";
        let image = from_config("solo:1".into(), &cfg, &config, vec![Layer::new(a, sa, gz.into()), Layer::new(b, sb, gz.into())]);
        store.put_image(image.clone()).unwrap();
        // A writer that lets the image go once the first bytes are out.
        struct Slow<'a> {
            out: Vec<u8>,
            store: &'a Store,
            removed: bool,
        }
        impl Write for Slow<'_> {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                if !self.removed {
                    self.removed = true;
                    self.store.remove_image("solo:1").unwrap();
                }
                self.out.extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut w = Slow { out: Vec::new(), store: &store, removed: false };
        save(&store, &[image], &mut w).unwrap();
        let other = Store::open(dir.join("other")).unwrap();
        let loaded = load(&other, w.out.as_slice()).unwrap();
        assert_eq!(loaded[0].layers.len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Two archives sharing a layer, loaded and removed at once over and
    /// over: a removal of one never deletes a blob the other's load wrote
    /// or found, between the write and the image being recorded.
    #[test]
    fn loads_and_removals_of_images_sharing_a_layer_do_not_race() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let archive = |name: &str, cmd: &str| {
            let src = Store::open(dir.join(format!("src-{cmd}"))).unwrap();
            let put = |bytes: &[u8]| {
                let mut w = src.ingest().unwrap();
                w.write_all(bytes).unwrap();
                w.finish().unwrap()
            };
            let (layer, size) = put(&vec![7u8; 64 * 1024]);
            let config = json!({"os": "linux", "architecture": "amd64", "created": "2026-01-01T00:00:00Z", "config": {"Cmd": [cmd]}, "rootfs": {"type": "layers", "diff_ids": [&layer]}});
            let (cfg, _) = put(&serde_json::to_vec(&config).unwrap());
            let image = from_config(name.into(), &cfg, &config, vec![Layer::new(layer, size, "application/vnd.oci.image.layer.v1.tar".into())]);
            src.put_image(image.clone()).unwrap();
            let mut tarball = Vec::new();
            save(&src, &[image], &mut tarball).unwrap();
            tarball
        };
        let (a, b) = (archive("a:1", "a"), archive("b:1", "b"));
        std::thread::scope(|s| {
            for (tarball, name) in [(&a, "a:1"), (&b, "b:1")] {
                let store = &store;
                s.spawn(move || {
                    for round in 0..300 {
                        let loaded = load(store, tarball.as_slice()).unwrap_or_else(|e| panic!("{name} round {round}: {e}"));
                        for l in &loaded[0].layers {
                            assert!(store.blob_path(&l.digest).unwrap().exists(), "{name} round {round}: its layer is gone");
                        }
                        store.remove_image(name).unwrap();
                    }
                });
            }
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let put = |bytes: &[u8]| {
            let mut w = store.ingest().unwrap();
            w.write_all(bytes).unwrap();
            w.finish().unwrap()
        };
        let raw_tar = crate::diffid::testing::layer_tar("etc/hi", b"hi\n");
        let gz_layer = crate::diffid::testing::gzip(&raw_tar);
        let config = json!({"os": "linux", "architecture": "arm64", "created": "2026-01-01T00:00:00Z",
            "config": {"Cmd": ["echo", "hi"], "Env": ["A=1"], "Labels": {"com.example.kind": "integration", "com.example.version": "2"}},
            "rootfs": {"type": "layers", "diff_ids": [crate::store::sha256_digest(&raw_tar)]}});
        let (cfg, _) = put(&serde_json::to_vec(&config).unwrap());
        let (layer, size) = put(&gz_layer);
        let image = from_config("demo:1".into(), &cfg, &config, vec![Layer::new(layer.clone(), size, media_type_of(&store.blob_path(&layer).unwrap()).unwrap().into())]);
        store.put_image(image.clone()).unwrap();

        let mut tarball = Vec::new();
        save(&store, std::slice::from_ref(&image), &mut tarball).unwrap();

        let other = Store::open(dir.join("other")).unwrap();
        let loaded = load(&other, tarball.as_slice()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "demo:1");
        assert_eq!(loaded[0].config.cmd, ["echo", "hi"]);
        assert_eq!(
            loaded[0]
                .config
                .labels
                .as_ref().unwrap()
                .get("com.example.kind")
                .map(String::as_str),
            Some("integration")
        );
        assert_eq!(
            loaded[0]
                .config
                .labels
                .as_ref().unwrap()
                .get("com.example.version")
                .map(String::as_str),
            Some("2")
        );
        assert_eq!(loaded[0].layers[0].digest, layer);
        assert!(loaded[0].layers[0].media_type.ends_with("gzip"));
        assert_eq!(other.find("demo:1").unwrap().unwrap().config_digest, cfg);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn empty_image_archive() -> Vec<u8> {
        let mut tar = tar::Builder::new(Vec::new());
        for (name, bytes) in [
            ("config.json", br#"{"os":"linux","architecture":"amd64","config":{},"rootfs":{"type":"layers","diff_ids":[]}}"#.as_slice()),
            ("manifest.json", br#"[{"Config":"config.json","RepoTags":["upload:complete"],"Layers":[]}]"#.as_slice()),
        ] {
            let mut header = tar::Header::new_ustar();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            tar.append_data(&mut header, name, bytes).unwrap();
        }
        tar.into_inner().unwrap()
    }

    #[test]
    fn load_consumes_the_upload_after_the_tar_terminator() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let mut bytes = empty_image_archive();
        // Docker archive writers may append additional blocking padding.
        bytes.extend_from_slice(&[0; 8192]);
        let mut upload = io::Cursor::new(bytes);
        assert_eq!(load(&store, &mut upload).unwrap().len(), 1);
        assert_eq!(upload.position(), upload.get_ref().len() as u64);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_incomplete_upload_cannot_publish_an_image() {
        struct InterruptedUpload(io::Cursor<Vec<u8>>);
        impl Read for InterruptedUpload {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                let count = self.0.read(buf)?;
                if count == 0 && !buf.is_empty() {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "request body cut short"));
                }
                Ok(count)
            }
        }
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        // The tar is complete but the HTTP upload (or decoder trailer) is not.
        let upload = InterruptedUpload(io::Cursor::new(empty_image_archive()));
        let error = load(&store, upload).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
        assert!(store.images().unwrap().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A layer the store keeps as a plain tar (built here) is saved gzipped,
    /// as BuildKit's are, and no gzip copy stays in the store.
    #[test]
    fn save_gzips_plain_tar_layers() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        store.use_native_checks();
        let put = |bytes: &[u8]| {
            let mut w = store.ingest().unwrap();
            w.write_all(bytes).unwrap();
            w.finish().unwrap()
        };
        let mut b = tar::Builder::new(Vec::new());
        let body = "hello asagiri\n".repeat(1000);
        let mut h = tar::Header::new_ustar();
        h.set_size(body.len() as u64);
        h.set_mode(0o644);
        h.set_entry_type(tar::EntryType::Regular);
        b.append_data(&mut h, "etc/hello.txt", body.as_bytes()).unwrap();
        let tar = b.into_inner().unwrap();
        let (layer, size) = put(&tar);
        let (empty, _) = put(&[0u8; 1024]);
        let config = json!({"os": "linux", "architecture": "amd64", "config": {}, "rootfs": {"type": "layers", "diff_ids": [&layer, &empty]}});
        let (cfg, _) = put(&serde_json::to_vec(&config).unwrap());
        let plain = "application/vnd.oci.image.layer.v1.tar";
        let image = from_config("built:1".into(), &cfg, &config, vec![
            Layer::new(layer.clone(), size, plain.into()),
            Layer::new(empty, 1024, plain.into()),
        ]);
        let blobs_before = std::fs::read_dir(dir.join("blobs/sha256")).unwrap().count();
        let mut tarball = Vec::new();
        save(&store, &[image], &mut tarball).unwrap();
        assert_eq!(std::fs::read_dir(dir.join("blobs/sha256")).unwrap().count(), blobs_before);
        assert_eq!(std::fs::read_dir(dir.join("tmp")).unwrap().count(), 0);

        let mut a = tar::Archive::new(tarball.as_slice());
        let mut files = HashMap::new();
        for e in a.entries().unwrap() {
            let mut e = e.unwrap();
            let p = e.path().unwrap().to_string_lossy().into_owned();
            let mut v = Vec::new();
            e.read_to_end(&mut v).unwrap();
            files.insert(p, v);
        }
        let manifest: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
        let layers: Vec<&str> = manifest[0]["Layers"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        let first = &files[layers[0]];
        assert_eq!(first[..10], [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff]);
        assert!(first.len() < tar.len() / 4);
        assert_eq!(layers[1], "blobs/sha256/4f4fb700ef54461cfa02571ae0db9a0dc1e0cdb5577484a6d75e68dc38e8acc1");
        // It loads back with the same diff (the config is untouched).
        let other = Store::open(dir.join("other")).unwrap();
        other.use_native_checks();
        let loaded = load(&other, tarball.as_slice()).unwrap();
        assert_eq!(loaded[0].layers[0].media_type, crate::compress::GZIP_LAYER);
        assert_eq!(loaded[0].config_digest, cfg);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_archives_without_a_manifest() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let mut b = tar::Builder::new(Vec::new());
        let mut h = tar::Header::new_ustar();
        h.set_size(1);
        h.set_entry_type(tar::EntryType::Regular);
        b.append_data(&mut h, "x", &b"x"[..]).unwrap();
        let bytes = b.into_inner().unwrap();
        assert!(load(&store, bytes.as_slice()).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The classic docker-archive layout (podman save, older docker save):
    /// the config is a top-level `<hex>.json`, layers are `<hex>.tar`, with
    /// a `repositories` file and, in the legacy layout, per-layer json.
    #[test]
    fn loads_classic_archives_with_a_top_level_config_json() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let add = |b: &mut tar::Builder<Vec<u8>>, name: &str, data: &[u8]| {
            let mut h = tar::Header::new_ustar();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_entry_type(tar::EntryType::Regular);
            b.append_data(&mut h, name, data).unwrap();
        };
        let mut layer = tar::Builder::new(Vec::new());
        add(&mut layer, "etc/hello.txt", b"hello asagiri\n");
        let layer = layer.into_inner().unwrap();
        let config = json!({"architecture": "arm64", "os": "linux", "created": "2026-11-09T00:00:00Z",
            "config": {"Env": ["PATH=/usr/bin"], "Cmd": ["/bin/true"]},
            "rootfs": {"type": "layers", "diff_ids": [crate::store::sha256_digest(&layer)]}});
        let config = serde_json::to_vec(&config).unwrap();
        let manifest = json!([{"Config": "91df036f.json", "RepoTags": ["minirepro:flat"], "Layers": ["5e1a.tar"]}]);

        let mut b = tar::Builder::new(Vec::new());
        add(&mut b, "91df036f.json", &config); // before manifest.json, as tar sorts it
        add(&mut b, "5e1a.tar", &layer);
        add(&mut b, "5e1a/json", b"{\"id\":\"5e1a\"}");
        add(&mut b, "index.json", b"{\"schemaVersion\":2}");
        add(&mut b, "manifest.json", &serde_json::to_vec(&manifest).unwrap());
        add(&mut b, "repositories", b"{\"minirepro\":{\"flat\":\"5e1a\"}}");
        let bytes = b.into_inner().unwrap();

        let images = load(&store, bytes.as_slice()).unwrap();
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].name, "minirepro:flat");
        assert_eq!(store.read_config(&images[0].config_digest).unwrap(), config);
        assert_eq!(images[0].layers.len(), 1);
        // Only the config and the layer stay in the store.
        let blobs = std::fs::read_dir(store.blob_path(&images[0].config_digest).unwrap().parent().unwrap()).unwrap().count();
        assert_eq!(blobs, 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn fast_path_skips_disk_write_for_existing_blobs() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let mut layer_builder = tar::Builder::new(Vec::new());
        add_file(&mut layer_builder, "data.txt", b"fast path test content\n");
        let layer_bytes = layer_builder.into_inner().unwrap();
        let layer_digest = crate::store::sha256_digest(&layer_bytes);
        let layer_hex = layer_digest.strip_prefix("sha256:").unwrap();

        let config = json!({"architecture": "arm64", "os": "linux", "created": "2026-11-23T00:00:00Z",
            "config": {"Cmd": ["/bin/sh"]},
            "rootfs": {"type": "layers", "diff_ids": [&layer_digest]}});
        let config_bytes = serde_json::to_vec(&config).unwrap();
        let config_digest = crate::store::sha256_digest(&config_bytes);
        let config_hex = config_digest.strip_prefix("sha256:").unwrap();

        let manifest = json!([{
            "Config": format!("blobs/sha256/{config_hex}"),
            "RepoTags": ["fastpath:v1"],
            "Layers": [format!("blobs/sha256/{layer_hex}")]
        }]);

        let mut archive = tar::Builder::new(Vec::new());
        add_file(&mut archive, &format!("blobs/sha256/{config_hex}"), &config_bytes);
        add_file(&mut archive, &format!("blobs/sha256/{layer_hex}"), &layer_bytes);
        add_file(&mut archive, "manifest.json", &serde_json::to_vec(&manifest).unwrap());
        let tar_data = archive.into_inner().unwrap();

        let first = load(&store, tar_data.as_slice()).unwrap();
        assert_eq!(first.len(), 1);
        let blob_path = store.blob_path(&layer_digest).unwrap();
        let mtime_before = std::fs::metadata(&blob_path).unwrap().modified().unwrap();

        // Second load hits the fast-path without rewriting the blob on disk.
        let second = load(&store, tar_data.as_slice()).unwrap();
        assert_eq!(second.len(), 1);
        let mtime_after = std::fs::metadata(&blob_path).unwrap().modified().unwrap();
        assert_eq!(mtime_before, mtime_after);

        // Also test fast-path on an OCI layout archive sharing the same layer.
        let oci_manifest = serde_json::to_vec(&json!({
            "schemaVersion": 2,
            "config": {"mediaType": "application/vnd.oci.image.config.v1+json", "digest": config_digest, "size": config_bytes.len()},
            "layers": [{"mediaType": "application/vnd.oci.image.layer.v1.tar", "digest": layer_digest, "size": layer_bytes.len()}],
        }))
        .unwrap();
        let oci_manifest_digest = crate::store::sha256_digest(&oci_manifest);
        let oci_manifest_hex = oci_manifest_digest.strip_prefix("sha256:").unwrap();
        let mut oci_archive = tar::Builder::new(Vec::new());
        add_file(&mut oci_archive, &format!("blobs/sha256/{config_hex}"), &config_bytes);
        add_file(&mut oci_archive, &format!("blobs/sha256/{layer_hex}"), &layer_bytes);
        add_file(&mut oci_archive, &format!("blobs/sha256/{oci_manifest_hex}"), &oci_manifest);
        add_index(&mut oci_archive, vec![json!({
            "mediaType": "application/vnd.oci.image.manifest.v1+json",
            "digest": oci_manifest_digest, "size": oci_manifest.len(),
            "annotations": {"org.opencontainers.image.ref.name": "fastpath-oci:v1"},
        })]);
        let third = load(&store, oci_archive.into_inner().unwrap().as_slice()).unwrap();
        assert_eq!(third.len(), 1);
        assert_eq!(std::fs::metadata(&blob_path).unwrap().modified().unwrap(), mtime_before);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn fast_path_rejects_tampered_tar_entry_matching_existing_blob_size() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let real_layer = b"authentic layer bytes!!";
        let (layer_digest, layer_size) = put(&store, real_layer);
        let layer_hex = layer_digest.strip_prefix("sha256:").unwrap();
        let config = serde_json::to_vec(&json!({"architecture": "amd64", "os": "linux", "config": {}})).unwrap();
        let (cfg_digest, _cfg_size) = put(&store, &config);
        let cfg_hex = cfg_digest.strip_prefix("sha256:").unwrap();

        // Keep an image referencing the authentic layer in the store.
        let existing = from_config("legit:1".into(), &cfg_digest, &serde_json::from_slice(&config).unwrap(), vec![Layer::new(
            layer_digest.clone(), layer_size, "application/vnd.oci.image.layer.v1.tar".into(),
        )]);
        store.put_image(existing).unwrap();

        // Adversarial archive claims path blobs/sha256/<H> with the same byte size
        // as the existing blob in the store, but different content.
        let tampered_layer = b"tampered! layer bytes!!";
        assert_eq!(tampered_layer.len() as u64, layer_size);
        let manifest = json!([{
            "Config": format!("blobs/sha256/{cfg_hex}"),
            "RepoTags": ["spoof:1"],
            "Layers": [format!("blobs/sha256/{layer_hex}")]
        }]);
        let mut archive = tar::Builder::new(Vec::new());
        add_file(&mut archive, &format!("blobs/sha256/{cfg_hex}"), &config);
        add_file(&mut archive, &format!("blobs/sha256/{layer_hex}"), tampered_layer);
        add_file(&mut archive, "manifest.json", &serde_json::to_vec(&manifest).unwrap());

        let err = load(&store, archive.into_inner().unwrap().as_slice()).unwrap_err();
        assert!(err.to_string().contains("damaged"), "{err}");
        assert!(store.find("spoof:1").unwrap().is_none());
        assert_eq!(std::fs::read(store.blob_path(&layer_digest).unwrap()).unwrap(), real_layer);

        // Same adversarial check against an OCI layout archive.
        let oci_manifest = serde_json::to_vec(&json!({
            "schemaVersion": 2,
            "config": {"mediaType": "application/vnd.oci.image.config.v1+json", "digest": cfg_digest, "size": config.len()},
            "layers": [{"mediaType": "application/vnd.oci.image.layer.v1.tar", "digest": layer_digest, "size": layer_size}],
        }))
        .unwrap();
        let oci_digest = crate::store::sha256_digest(&oci_manifest);
        let oci_hex = oci_digest.strip_prefix("sha256:").unwrap();
        let mut oci_archive = tar::Builder::new(Vec::new());
        add_file(&mut oci_archive, &format!("blobs/sha256/{cfg_hex}"), &config);
        add_file(&mut oci_archive, &format!("blobs/sha256/{layer_hex}"), tampered_layer);
        add_file(&mut oci_archive, &format!("blobs/sha256/{oci_hex}"), &oci_manifest);
        add_index(&mut oci_archive, vec![json!({
            "mediaType": "application/vnd.oci.image.manifest.v1+json",
            "digest": oci_digest, "size": oci_manifest.len(),
            "annotations": {"org.opencontainers.image.ref.name": "spoof-oci:1"},
        })]);
        let err = load(&store, oci_archive.into_inner().unwrap().as_slice()).unwrap_err();
        assert!(err.to_string().contains("damaged"), "{err}");
        assert!(store.find("spoof-oci:1").unwrap().is_none());

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_invalid_oci_tags_and_cleans_up_new_blobs() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        // Pre-seed one blob in store; it must survive a refused load.
        let (kept_layer, kept_size) = put(&store, b"preexisting layer");
        let kept_hex = kept_layer.strip_prefix("sha256:").unwrap();
        let config = serde_json::to_vec(&json!({"architecture": "amd64", "os": "linux", "config": {}})).unwrap();
        let (cfg_digest, _cfg_size) = put(&store, &config);
        let cfg_hex = cfg_digest.strip_prefix("sha256:").unwrap();
        store.put_image(from_config("kept:1".into(), &cfg_digest, &serde_json::from_slice(&config).unwrap(), vec![Layer::new(
            kept_layer.clone(), kept_size, "application/vnd.oci.image.layer.v1.tar".into(),
        )])).unwrap();

        let fresh_config = serde_json::to_vec(&json!({"architecture": "amd64", "os": "linux", "config": {"Cmd": ["/bin/bad"]}})).unwrap();
        let fresh_cfg_digest = crate::store::sha256_digest(&fresh_config);
        let fresh_cfg_hex = fresh_cfg_digest.strip_prefix("sha256:").unwrap();
        let manifest = serde_json::to_vec(&json!({
            "schemaVersion": 2,
            "config": {"mediaType": "application/vnd.oci.image.config.v1+json", "digest": fresh_cfg_digest, "size": fresh_config.len()},
            "layers": [{"mediaType": "application/vnd.oci.image.layer.v1.tar", "digest": kept_layer, "size": kept_size}],
        }))
        .unwrap();
        let man_digest = crate::store::sha256_digest(&manifest);
        let man_hex = man_digest.strip_prefix("sha256:").unwrap();

        let mut b = tar::Builder::new(Vec::new());
        add_file(&mut b, &format!("blobs/sha256/{cfg_hex}"), &config);
        add_file(&mut b, &format!("blobs/sha256/{kept_hex}"), b"preexisting layer");
        add_file(&mut b, &format!("blobs/sha256/{fresh_cfg_hex}"), &fresh_config);
        add_file(&mut b, &format!("blobs/sha256/{man_hex}"), &manifest);
        add_index(&mut b, vec![json!({
            "mediaType": "application/vnd.oci.image.manifest.v1+json",
            "digest": man_digest, "size": manifest.len(),
            "annotations": {"org.opencontainers.image.ref.name": format!("alpine@sha256:{}", "a".repeat(64))},
        })]);

        assert!(load(&store, b.into_inner().unwrap().as_slice()).is_err());
        assert!(store.has_blob(&kept_layer, kept_size));
        assert!(!store.has_blob(&fresh_cfg_digest, fresh_config.len() as u64));
        assert!(!store.has_blob(&man_digest, manifest.len() as u64));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tags_get_latest() {
        assert_eq!(tagged("alpine"), "alpine:latest");
        assert_eq!(tagged("localhost:5000/app"), "localhost:5000/app:latest");
        assert_eq!(tagged("app:1"), "app:1");
    }

    #[test]
    fn rejects_invalid_repo_tags_and_cleans_up_blobs() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let config = br#"{"architecture":"amd64","os":"linux","config":{},"rootfs":{"type":"layers","diff_ids":[]}}"#;
        let upper_digest = format!("alpine@sha256:{}", "A".repeat(64));
        for bad_tag in ["evil\".com/x:1", "alpine@sha256:short", "alpine@md5:1234", "alpine@notadigest", upper_digest.as_str()] {
            let manifest = json!([{"Config": "cfg.json", "RepoTags": [bad_tag], "Layers": []}]);
            let mut b = tar::Builder::new(Vec::new());
            add_file(&mut b, "cfg.json", config);
            add_file(&mut b, "manifest.json", &serde_json::to_vec(&manifest).unwrap());
            let bytes = b.into_inner().unwrap();

            assert!(load(&store, bytes.as_slice()).is_err(), "{bad_tag}");
            assert!(store.images().unwrap().is_empty(), "{bad_tag}");
            assert_eq!(std::fs::read_dir(dir.join("blobs/sha256")).unwrap().count(), 0, "{bad_tag}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn loads_and_round_trips_digest_pinned_references_without_forging_repo_digests() {
        let dir = scratch();
        let src = Store::open(dir.join("src")).unwrap();
        let dst = Store::open(dir.join("dst")).unwrap();

        let mut lb = tar::Builder::new(Vec::new());
        add_file(&mut lb, "app.txt", b"digest-pinned\n");
        let layer_bytes = lb.into_inner().unwrap();
        let (layer_digest, _) = put(&src, &layer_bytes);
        let config = json!({
            "architecture": "arm64",
            "os": "linux",
            "config": {"Cmd": ["sh"]},
            "rootfs": {"type": "layers", "diff_ids": [&layer_digest]},
        });
        let (cfg_digest, _) = put(&src, &serde_json::to_vec(&config).unwrap());
        let pinned = format!("mirror.gcr.io/library/alpine@sha256:{}", "e".repeat(64));

        // `save` leaves digest references out of RepoTags, as Docker does
        // (saved_digest_references_are_untagged); `asagiri import` writes
        // them, so the archive here names the pinned reference itself.
        let mut b = tar::Builder::new(Vec::new());
        add_blob(&mut b, &src, &cfg_digest);
        add_blob(&mut b, &src, &layer_digest);
        let blob = |d: &str| format!("blobs/sha256/{}", d.strip_prefix("sha256:").unwrap());
        let manifest = json!([{"Config": blob(&cfg_digest), "RepoTags": [&pinned], "Layers": [blob(&layer_digest)]}]);
        add_file(&mut b, "manifest.json", &serde_json::to_vec(&manifest).unwrap());
        let tarball = b.into_inner().unwrap();
        let loaded = load(&dst, tarball.as_slice()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, pinned);
        assert_eq!(loaded[0].repo_digest(), None);
        assert_eq!(dst.find(&pinned).unwrap().unwrap().config_digest, cfg_digest);

        // Docker Hub short form normalizes (`docker.io/library/alpine@sha256:...` -> `alpine@sha256:...`).
        let hub_pinned = format!("docker.io/library/alpine@sha256:{}", "b".repeat(64));
        let short_pinned = format!("alpine@sha256:{}", "b".repeat(64));
        let cfg_raw = br#"{"architecture":"amd64","os":"linux","config":{},"rootfs":{"type":"layers","diff_ids":[]}}"#;
        let manifest = json!([{"Config": "cfg.json", "RepoTags": [hub_pinned], "Layers": []}]);
        let mut b = tar::Builder::new(Vec::new());
        add_file(&mut b, "cfg.json", cfg_raw);
        add_file(&mut b, "manifest.json", &serde_json::to_vec(&manifest).unwrap());
        let loaded2 = load(&dst, b.into_inner().unwrap().as_slice()).unwrap();
        assert_eq!(loaded2[0].name, short_pinned);
        assert_eq!(loaded2[0].repo_digest(), None);
        assert!(dst.find(&short_pinned).unwrap().is_some());

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn failed_loads_remove_ingested_blobs_and_save_skips_untagged_ids() {
        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let mut b = tar::Builder::new(Vec::new());
        for (name, body) in [("layer1.tar", &b"one"[..]), ("layer2.tar", &b"two"[..])] {
            let mut h = tar::Header::new_ustar();
            h.set_size(body.len() as u64);
            h.set_mode(0o644);
            h.set_entry_type(tar::EntryType::Regular);
            b.append_data(&mut h, name, body).unwrap();
        }
        let mut cut = b.into_inner().unwrap();
        cut.truncate(512 + 300);
        assert!(load(&store, cut.as_slice()).is_err());
        assert_eq!(std::fs::read_dir(dir.join("blobs/sha256")).unwrap().count(), 0);

        let put = |bytes: &[u8]| {
            let mut w = store.ingest().unwrap();
            w.write_all(bytes).unwrap();
            w.finish().unwrap()
        };
        let (layer, size) = put(b"layer");
        let cfg = json!({"os": "linux", "architecture": "arm64", "config": {}, "rootfs": {"type": "layers", "diff_ids": [&layer]}});
        let (cfg_digest, _) = put(&serde_json::to_vec(&cfg).unwrap());
        let layers = vec![Layer::new(layer, size, "application/vnd.oci.image.layer.v1.tar".into())];
        let named = from_config("demo:1".into(), &cfg_digest, &cfg, layers.clone());
        let untagged = from_config(cfg_digest.clone(), &cfg_digest, &cfg, layers);
        let mut tarball = Vec::new();
        save(&store, &[named, untagged], &mut tarball).unwrap();

        let other = Store::open(dir.join("other")).unwrap();
        let loaded = load(&other, tarball.as_slice()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "demo:1");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn refuses_mismatched_diff_ids_and_oci_polyglots_and_cleans_up_blobs() {
        use crate::diffid::testing::{gzip, layer_tar, polyglot, sha256};
        let dir = scratch();
        let staging = Store::open(dir.join("staging")).unwrap();
        let target = Store::open(dir.join("target")).unwrap();

        let real = layer_tar("etc/os-release", b"real\n");
        let evil = layer_tar("etc/os-release", b"evil\n");
        let real_cfg = serde_json::to_vec(&json!({
            "architecture": "amd64", "os": "linux", "config": {"Cmd": ["sh"]},
            "rootfs": {"type": "layers", "diff_ids": [sha256(&real)]},
        }))
        .unwrap();

        // 1. Docker archive with stolen config + evil layer: rejected and blobs removed.
        let mut docker_bad = tar::Builder::new(Vec::new());
        add_file(&mut docker_bad, "cfg.json", &real_cfg);
        add_file(&mut docker_bad, "evil.tar.gz", &gzip(&evil));
        add_file(&mut docker_bad, "manifest.json", &serde_json::to_vec(&json!([{"Config": "cfg.json", "RepoTags": ["spoof:docker"], "Layers": ["evil.tar.gz"]}])).unwrap());
        assert!(load(&target, docker_bad.into_inner().unwrap().as_slice()).is_err());
        assert!(target.images().unwrap().is_empty());
        assert_eq!(std::fs::read_dir(dir.join("target/blobs/sha256")).unwrap().count(), 0);

        // 2. OCI archive with stolen config + evil layer: rejected and blobs removed.
        let mut oci_bad = tar::Builder::new(Vec::new());
        let mut d = add_image_with_layer(&mut oci_bad, &staging, "amd64", &gzip(&evil), &sha256(&real), "application/vnd.oci.image.layer.v1.tar+gzip");
        d["annotations"] = json!({"org.opencontainers.image.ref.name": "spoof:oci"});
        add_index(&mut oci_bad, vec![d]);
        assert!(load(&target, oci_bad.into_inner().unwrap().as_slice()).is_err());
        assert!(target.images().unwrap().is_empty());
        assert_eq!(std::fs::read_dir(dir.join("target/blobs/sha256")).unwrap().count(), 0);

        // 3. OCI archive with gzip+tar polyglot declared as plain `.tar` mediaType: rejected!
        let poly = polyglot(&real, b"evil-tar\n");
        let mut oci_poly = tar::Builder::new(Vec::new());
        let d_poly = add_image_with_layer(&mut oci_poly, &staging, "amd64", &poly, &sha256(&real), "application/vnd.oci.image.layer.v1.tar");
        add_index(&mut oci_poly, vec![d_poly]);
        let err = load(&target, oci_poly.into_inner().unwrap().as_slice()).unwrap_err();
        assert!(err.to_string().contains("magic bytes"), "{err}");
        assert_eq!(std::fs::read_dir(dir.join("target/blobs/sha256")).unwrap().count(), 0);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn loads_legacy_uppercase_rootfs_without_type_and_preserves_config_digest() {
        use crate::diffid::testing::{layer_tar, sha256};
        let dir = scratch();
        let store = Store::open(&dir).unwrap();

        // Exact minimal #1064 reproduction: uppercase RootFS, omitted type, empty diff_ids.
        let cfg_raw = b"{\"architecture\":\"amd64\",\"os\":\"linux\",\"config\":{},\"RootFS\":{\"diff_ids\":[]}}\n";
        let expected_id = sha256(cfg_raw);
        let manifest = br#"[{"Config":"config.json","RepoTags":["asagiri-load-repro:latest"],"Layers":[]}]"#;
        let mut b = tar::Builder::new(Vec::new());
        add_file(&mut b, "config.json", cfg_raw);
        add_file(&mut b, "manifest.json", manifest);
        let loaded = load(&store, b.into_inner().unwrap().as_slice()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "asagiri-load-repro:latest");
        assert_eq!(loaded[0].config_digest, expected_id);
        assert_eq!(store.read_config(&loaded[0].config_digest).unwrap(), cfg_raw);
        assert!(store.checked_diff_ids(&loaded[0]).unwrap().is_empty());

        // Legacy RootFS with a real layer and omitted type also loads and round-trips through save.
        let app = layer_tar("app.txt", b"spring\n");
        let app_diff = sha256(&app);
        let cfg2 = format!(
            "{{\"architecture\":\"amd64\",\"os\":\"linux\",\"config\":{{\"Cmd\":[\"/app\"]}},\"RootFS\":{{\"diff_ids\":[\"{app_diff}\"]}}}}"
        );
        let mut b2 = tar::Builder::new(Vec::new());
        add_file(&mut b2, "config.json", cfg2.as_bytes());
        add_file(&mut b2, "app.tar", &app);
        add_file(
            &mut b2,
            "manifest.json",
            br#"[{"Config":"config.json","RepoTags":["legacy-layer:1"],"Layers":["app.tar"]}]"#,
        );
        let loaded2 = load(&store, b2.into_inner().unwrap().as_slice()).unwrap();
        assert_eq!(loaded2[0].config_digest, sha256(cfg2.as_bytes()));
        assert_eq!(store.checked_diff_ids(&loaded2[0]).unwrap(), vec![app_diff]);

        // Explicit unknown RootFS.type is still rejected.
        let bad_cfg = br#"{"architecture":"amd64","os":"linux","config":{},"RootFS":{"type":"tar","diff_ids":[]}}"#;
        let mut b_bad = tar::Builder::new(Vec::new());
        add_file(&mut b_bad, "config.json", bad_cfg);
        add_file(&mut b_bad, "manifest.json", br#"[{"Config":"config.json","RepoTags":["bad:1"],"Layers":[]}]"#);
        let err = load(&store, b_bad.into_inner().unwrap().as_slice()).unwrap_err();
        assert!(err.to_string().contains("rootfs.type"), "{err}");

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn loads_spring_boot_zero_byte_layer_placeholders_from_local_store_and_rejects_missing() {
        use crate::diffid::testing::{gzip, layer_tar, sha256};
        let dir = scratch();
        let store = Store::open(&dir).unwrap();

        // Seed local store with a base image holding one gzipped layer and one plain-tar layer.
        let base1_tar = layer_tar("cnb/base1", b"jammy-base\n");
        let base1_gz = gzip(&base1_tar);
        let base1_diff = sha256(&base1_tar);
        let (base1_blob, base1_sz) = put(&store, &base1_gz);

        let base2_tar = layer_tar("cnb/base2", b"lifecycle\n");
        let base2_diff = sha256(&base2_tar);
        let (base2_blob, base2_sz) = put(&store, &base2_tar);

        let base_cfg = json!({
            "architecture": "amd64",
            "os": "linux",
            "config": {},
            "rootfs": {"type": "layers", "diff_ids": [&base1_diff, &base2_diff]},
        });
        let (base_cfg_digest, _) = put(&store, &serde_json::to_vec(&base_cfg).unwrap());
        let base_img = from_config(
            "paketobuildpacks/builder:base".into(),
            &base_cfg_digest,
            &base_cfg,
            vec![
                Layer::new(base1_blob.clone(), base1_sz, "application/vnd.oci.image.layer.v1.tar+gzip".into()),
                Layer::new(base2_blob.clone(), base2_sz, "application/vnd.oci.image.layer.v1.tar".into()),
            ],
        );
        store.put_image(base_img).unwrap();

        // Spring Boot ImageArchive style tarball: base layers are 0-byte placeholders, top layer is real.
        let app_tar = layer_tar("workspace/app.jar", b"jar-bytes\n");
        let app_diff = sha256(&app_tar);
        let builder_cfg = serde_json::to_vec(&json!({
            "architecture": "amd64",
            "os": "linux",
            "config": {"Cmd": ["/cnb/process/web"]},
            "RootFS": {"diff_ids": [&base1_diff, &base2_diff, &app_diff]},
        }))
        .unwrap();
        let manifest = serde_json::to_vec(&json!([{
            "Config": "config.json",
            "RepoTags": ["pack.local/builder/spring:latest"],
            "Layers": ["placeholder-0.tar", "placeholder-1.tar", "app.tar"],
        }]))
        .unwrap();
        let mut sb = tar::Builder::new(Vec::new());
        add_file(&mut sb, "config.json", &builder_cfg);
        add_file(&mut sb, "placeholder-0.tar", b"");
        add_file(&mut sb, "placeholder-1.tar", b"");
        add_file(&mut sb, "app.tar", &app_tar);
        add_file(&mut sb, "manifest.json", &manifest);
        let archive_bytes = sb.into_inner().unwrap();

        let loaded = load(&store, archive_bytes.as_slice()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].layers.len(), 3);
        assert_eq!(loaded[0].layers[0].digest, base1_blob);
        assert_eq!(loaded[0].layers[0].size, base1_sz);
        assert_eq!(loaded[0].layers[0].media_type, "application/vnd.oci.image.layer.v1.tar+gzip");
        assert_eq!(loaded[0].layers[1].digest, base2_blob);
        assert_eq!(loaded[0].layers[1].size, base2_sz);
        assert_eq!(loaded[0].layers[2].digest, sha256(&app_tar));
        store.check_image(&loaded[0]).unwrap();
        // Unused 0-byte sha256("") blob is cleaned up after load.
        assert!(!store.blob_path(&sha256(b"")).unwrap().exists());

        // Into an empty store lacking the base layers, the 0-byte placeholder is refused and cleaned up.
        let empty = Store::open(dir.join("empty")).unwrap();
        let err = load(&empty, archive_bytes.as_slice()).unwrap_err();
        assert!(err.to_string().contains("empty placeholder"), "{err}");
        assert!(empty.images().unwrap().is_empty());
        assert_eq!(std::fs::read_dir(dir.join("empty/blobs/sha256")).unwrap().count(), 0);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_with_pack_round_trips_evicted_layer_and_rewrites_diff_ids_coherently() {
        use crate::diffid::testing::{gzip, layer_tar, sha256};

        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let orig_tar = layer_tar("etc/app.txt", b"original-payload\n");
        let orig_diff = sha256(&orig_tar);
        let orig_gz = gzip(&orig_tar);
        let (orig_digest, orig_size) = put(&store, &orig_gz);

        let cfg_val = json!({
            "os": "linux",
            "architecture": "amd64",
            "created": "2026-12-01T00:00:00Z",
            "config": {"Cmd": ["sh"]},
            "rootfs": {"type": "layers", "diff_ids": [&orig_diff]},
        });
        let (cfg_digest, _) = put(&store, &serde_json::to_vec(&cfg_val).unwrap());
        let mut layer = Layer::new(orig_digest.clone(), orig_size, "application/vnd.oci.image.layer.v1.tar+gzip".into());
        layer.diff_id = Some(orig_diff.clone());
        layer.unpacked_bytes = Some(orig_tar.len() as u64);
        // A pulled layer whose registry no longer answers at save time: the
        // one case left where the save rebuilds it from the guest.
        layer.source = Some("registry.invalid/evicted-save".into());
        let image = from_config("evicted-save:1".into(), &cfg_digest, &cfg_val, vec![layer]);
        store.put_image(image.clone()).unwrap();

        // Evict the compressed host layer blob after storing.
        assert!(store.evict_unpacked_blob(&orig_digest) >= orig_size);
        assert!(!store.blob_path(&orig_digest).unwrap().exists());

        // Pack produces a normalized tar with different bytes (and therefore new diff_id),
        // exercising full coherent config.rootfs.diff_ids + manifest rewrite.
        let repacked_tar = layer_tar("etc/app.txt", b"repacked-normalized-payload\n");
        let repacked_diff = sha256(&repacked_tar);
        assert_ne!(repacked_diff, orig_diff);
        let pack = |digest: &str, out: &mut dyn Write| -> io::Result<u64> {
            assert_eq!(digest, orig_digest);
            out.write_all(&repacked_tar)?;
            Ok(repacked_tar.len() as u64)
        };

        let mut tarball = Vec::new();
        save_with_pack(&store, std::slice::from_ref(&image), &mut tarball, Some(&pack)).unwrap();
        assert_eq!(std::fs::read_dir(dir.join("tmp")).unwrap().count(), 0);
        assert_eq!(store.find("evicted-save:1").unwrap().unwrap().config_digest, cfg_digest, "local index stays unmutated");

        // `load` enforces strict `diff_id` verification against the saved config JSON.
        let dst = Store::open(dir.join("dst")).unwrap();
        let loaded = load(&dst, tarball.as_slice()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "evicted-save:1");
        assert_eq!(dst.checked_diff_ids(&loaded[0]).unwrap(), vec![repacked_diff]);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Kiri issue 1478: a loaded layer stays on the host once the guest has
    /// unpacked it, so `docker save` sends the bytes the image's config
    /// names and the buildpacks lifecycle finds its layers by diff ID.
    #[test]
    fn save_after_unpack_sends_a_loaded_layer_as_loaded() {
        use crate::diffid::testing::{layer_tar, sha256};

        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        let app_tar = layer_tar("workspace/app.jar", b"jar-bytes\n");
        let app_diff = sha256(&app_tar);
        let cfg = serde_json::to_vec(&json!({
            "architecture": "amd64",
            "os": "linux",
            "config": {"Cmd": ["/cnb/process/web"]},
            "rootfs": {"type": "layers", "diff_ids": [&app_diff]},
        }))
        .unwrap();
        let manifest = serde_json::to_vec(&json!([{
            "Config": "config.json",
            "RepoTags": ["pack.local/app:1"],
            "Layers": ["app.tar"],
        }]))
        .unwrap();
        let add_file = |b: &mut tar::Builder<Vec<u8>>, name: &str, bytes: &[u8]| {
            let mut h = tar::Header::new_gnu();
            h.set_path(name).unwrap();
            h.set_size(bytes.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append(&h, bytes).unwrap();
        };
        let mut sb = tar::Builder::new(Vec::new());
        add_file(&mut sb, "config.json", &cfg);
        add_file(&mut sb, "app.tar", &app_tar);
        add_file(&mut sb, "manifest.json", &manifest);
        let loaded = load(&store, sb.into_inner().unwrap().as_slice()).unwrap();
        let layer = loaded[0].layers[0].digest.clone();

        // The guest has unpacked it: recorded as the engine records it, then
        // offered for eviction as the engine offers it.
        store.mark_layers_unpacked(&[(layer.clone(), app_diff.clone(), app_tar.len() as u64)]).unwrap();
        assert_eq!(store.evict_unpacked_blob(&layer), 0);
        assert!(store.blob_path(&layer).unwrap().is_file());

        let image = store.find("pack.local/app:1").unwrap().unwrap();
        let pack = |_: &str, _: &mut dyn Write| -> io::Result<u64> { panic!("a loaded layer was rebuilt from the guest") };
        let mut tarball = Vec::new();
        save_with_pack(&store, std::slice::from_ref(&image), &mut tarball, Some(&pack)).unwrap();

        // Saved as it was loaded: same config, so the same image ID and diff IDs.
        let dst = Store::open(dir.join("dst")).unwrap();
        let again = load(&dst, tarball.as_slice()).unwrap();
        assert_eq!(again[0].config_digest, image.config_digest);
        assert_eq!(dst.checked_diff_ids(&again[0]).unwrap(), vec![app_diff]);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn load_zero_byte_placeholder_reuses_evicted_guest_layer() {
        use crate::diffid::testing::{gzip, layer_tar, sha256};

        let dir = scratch();
        let store = Store::open(&dir).unwrap();
        store.use_native_checks();

        let base_tar = layer_tar("lib/base.so", b"base-runtime\n");
        let base_diff = sha256(&base_tar);
        let base_gz = gzip(&base_tar);
        let (base_blob, base_sz) = put(&store, &base_gz);
        let base_cfg = json!({
            "architecture": "amd64",
            "os": "linux",
            "config": {},
            "rootfs": {"type": "layers", "diff_ids": [&base_diff]},
        });
        let (base_cfg_digest, _) = put(&store, &serde_json::to_vec(&base_cfg).unwrap());
        let mut base_layer = Layer::new(base_blob.clone(), base_sz, "application/vnd.oci.image.layer.v1.tar+gzip".into());
        base_layer.diff_id = Some(base_diff.clone());
        base_layer.unpacked_bytes = Some(base_tar.len() as u64);
        // The run image a buildpack build pulled: its layers may be evicted.
        base_layer.source = Some("registry.invalid/run-image".into());
        let base_img = from_config("base:evicted".into(), &base_cfg_digest, &base_cfg, vec![base_layer]);
        store.put_image(base_img).unwrap();

        // Evict the base layer blob so only the guest copy and Layer.diff_id remain.
        assert!(store.evict_unpacked_blob(&base_blob) >= base_sz);
        assert!(!store.blob_path(&base_blob).unwrap().exists());

        let app_tar = layer_tar("workspace/app.jar", b"jar-bytes\n");
        let app_diff = sha256(&app_tar);
        let builder_cfg = serde_json::to_vec(&json!({
            "architecture": "amd64",
            "os": "linux",
            "config": {"Cmd": ["/cnb/process/web"]},
            "RootFS": {"diff_ids": [&base_diff, &app_diff]},
        }))
        .unwrap();
        let manifest = serde_json::to_vec(&json!([{
            "Config": "config.json",
            "RepoTags": ["pack.local/builder/spring-evicted:latest"],
            "Layers": ["base.tar", "app.tar"],
        }]))
        .unwrap();
        let add_file = |b: &mut tar::Builder<Vec<u8>>, name: &str, bytes: &[u8]| {
            let mut h = tar::Header::new_gnu();
            h.set_path(name).unwrap();
            h.set_size(bytes.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append(&h, bytes).unwrap();
        };
        let mut sb = tar::Builder::new(Vec::new());
        add_file(&mut sb, "config.json", &builder_cfg);
        add_file(&mut sb, "base.tar", b"");
        add_file(&mut sb, "app.tar", &app_tar);
        add_file(&mut sb, "manifest.json", &manifest);
        let archive_bytes = sb.into_inner().unwrap();

        let loaded = load(&store, archive_bytes.as_slice()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].layers.len(), 2);
        assert_eq!(loaded[0].layers[0].digest, base_blob);
        assert_eq!(loaded[0].layers[0].size, base_sz);
        assert_eq!(loaded[0].layers[0].media_type, "application/vnd.oci.image.layer.v1.tar+gzip");
        assert_eq!(loaded[0].layers[0].diff_id.as_deref(), Some(base_diff.as_str()));
        assert_eq!(loaded[0].layers[0].unpacked_bytes, Some(base_tar.len() as u64));
        assert_eq!(loaded[0].layers[1].digest, sha256(&app_tar));
        assert_eq!(store.checked_diff_ids(&loaded[0]).unwrap(), vec![base_diff, app_diff]);

        // Surviving daemon restart / Store::check() retains both images cleanly.
        drop(store);
        let reopened = Store::open(&dir).unwrap();
        reopened.check().unwrap();
        assert!(reopened.find("pack.local/builder/spring-evicted:latest").unwrap().is_some());

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
