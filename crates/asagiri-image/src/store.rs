//! Content-addressed blob store and the image index on the host.
//!
//! Layout under the data directory:
//!
//! ```text
//! blobs/sha256/<hex>     compressed layers and configs, exactly as the registry served them
//! images.json            the image index
//! images.lock            held while the index is read, changed and rewritten
//! tmp/                   in-flight downloads, renamed into blobs/ once verified
//! ```
//!
//! The index is only ever replaced whole, by renaming a finished temporary
//! file over it, so a reader sees the old index or the new one, never a mix.
//! A change reads the index and writes it back with the lock held, so two
//! pulls or builds finishing together cannot lose each other's image. An
//! index whose leading complete array is followed by stale bytes (left by an
//! older Asagiri's concurrent writers) is copied to `images.json.corrupt.*`
//! and rewritten with that array; any other unreadable index is left unchanged.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// The most an image config may be: real ones are a few KB.
pub const MAX_CONFIG: u64 = 16 << 20;

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::reference::Reference;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Layer {
    pub digest: String,
    pub size: u64,
    pub media_type: String,
}

/// What a container needs from the image config to start.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunConfig {
    #[serde(default)]
    pub env: Vec<String>,
    #[serde(default)]
    pub entrypoint: Vec<String>,
    #[serde(default)]
    pub cmd: Vec<String>,
    #[serde(default)]
    pub working_dir: String,
    #[serde(default)]
    pub user: String,
    /// The image's `config.Labels`, sorted so two loads of one image agree.
    /// None identifies an older index: its labels still live in the config blob.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels: Option<std::collections::BTreeMap<String, String>>,
}

impl RunConfig {
    /// The labels as the Docker Engine API shows them: the map for an image
    /// that has labels, `null` for one without, as Docker's inspect does for
    /// an image with no LABEL (alpine, say).
    pub fn labels_json(&self) -> serde_json::Value {
        self.labels.as_ref().filter(|labels| !labels.is_empty())
            .map_or(serde_json::Value::Null, |labels| serde_json::json!(labels))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Image {
    /// Short reference, e.g. `alpine:latest`.
    pub name: String,
    /// Digest of the platform manifest.
    pub digest: String,
    /// Digest of the multi-arch index the manifest was picked from, when the
    /// registry served one. Docker lists it in RepoDigests, and a pull by
    /// that digest must find the image by it.
    #[serde(default)]
    pub index_digest: Option<String>,
    /// This name was made locally, even if another tag in its repository
    /// has a registry digest. A pull or push of this exact name clears it.
    /// Old records lack tag provenance; leave their registry tags to the
    /// registry rather than hiding other platforms behind one local image.
    #[serde(default)]
    pub local_tag: bool,
    pub config_digest: String,
    pub layers: Vec<Layer>,
    /// Compressed size of all layers, which is what `docker images` reports too.
    pub size: u64,
    pub platform: String,
    /// When the image was built, as written in its config (RFC 3339).
    #[serde(default)]
    pub created: String,
    /// Unix seconds when this image was pulled.
    pub pulled_at: u64,
    pub config: RunConfig,
    /// The Docker Hub mirror (`host[:port]`) a pull took the image from,
    /// when it did not come from the registry its name says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror: Option<String>,
}

impl Image {
    /// A repository tag, excluding an image ID or a registry digest reference.
    /// Digest references belong in RepoDigests, never a save archive's RepoTags.
    pub fn repo_tag(&self) -> Option<&str> {
        (self.name != self.config_digest && !self.name.contains('@')).then_some(self.name.as_str())
    }

    /// The repository part of `name`: `alpine`, `ghcr.io/o/r`.
    pub fn repo(&self) -> &str {
        if let Some((repo, _)) = self.name.split_once('@') {
            return repo;
        }
        match self.name.rsplit_once(':') {
            Some((repo, tag)) if !tag.contains('/') => repo,
            _ => &self.name,
        }
    }

    /// `repo@digest` as Docker shows it, by the index's digest if there was one.
    /// None for an image no registry has yet (built, loaded, committed, tagged
    /// for another repository): its digest is its config's, which a manifest's
    /// can never be, as the manifest holds it.
    pub fn repo_digest(&self) -> Option<String> {
        let d = self.index_digest.as_deref().unwrap_or(&self.digest);
        (d != self.config_digest).then(|| format!("{}@{d}", self.repo()))
    }

    /// This image under another name (`docker tag`). Its registry digests
    /// belong to its repository: in another one it has none until a push.
    pub fn tagged(&self, name: String) -> Image {
        let mut i = Image { name, ..self.clone() };
        if i.name != self.name {
            i.local_tag = true;
        }
        if i.repo() != self.repo() {
            i.digest = self.config_digest.clone();
            i.index_digest = None;
        }
        i
    }

    /// True if `r` names this image: its name, or a digest of its repository
    /// that is the image's manifest or the index it came from.
    pub fn matches(&self, r: &Reference) -> bool {
        if !r.is_digest() {
            return self.name == r.short();
        }
        let same_repo = Reference::parse(&self.name).is_ok_and(|n| n.registry == r.registry && n.repository == r.repository);
        same_repo && (self.digest == r.reference || self.index_digest.as_deref() == Some(r.reference.as_str()))
    }

    /// Every blob digest this image record owns in the store: its config,
    /// its layers, and (when pulled from a registry) its raw manifest and
    /// multi-arch index blobs so Asagiri's build mirror can serve exact
    /// digest-verified bytes.
    pub fn referenced_digests(&self) -> impl Iterator<Item = &str> {
        let manifest = (self.digest != self.config_digest).then_some(self.digest.as_str());
        std::iter::once(self.config_digest.as_str())
            .chain(manifest)
            .chain(self.index_digest.as_deref())
            .chain(self.layers.iter().map(|l| l.digest.as_str()))
    }
}

#[derive(Debug)]
pub struct Store {
    root: PathBuf,
}

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Taken around a blob's rename into place by a writer that holds it
/// ([`Ingest::finish_pinned`]) and around a removal's check of the holds
/// and its delete, so the two never interleave.
static BLOB_LOCK: Mutex<()> = Mutex::new(());

/// Blobs something in this process is using that an image's removal must
/// not delete (a save or a push still sending them, a load until its images
/// are recorded), by path, with how many hold each. One table for the
/// process, so every `Store` of one folder shares it.
static PINNED: Mutex<std::collections::BTreeMap<PathBuf, usize>> = Mutex::new(std::collections::BTreeMap::new());

/// A blob kept from deletion until this is dropped ([`Store::pin`]).
#[derive(Debug)]
pub struct Pin(Option<PathBuf>);

impl Pin {
    fn take(path: PathBuf) -> Pin {
        *PINNED.lock().unwrap_or_else(|e| e.into_inner()).entry(path.clone()).or_insert(0) += 1;
        Pin(Some(path))
    }
}

impl Drop for Pin {
    fn drop(&mut self) {
        let Some(p) = self.0.take() else { return };
        let mut m = PINNED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = m.get_mut(&p) {
            *n -= 1;
            if *n == 0 {
                m.remove(&p);
            }
        }
    }
}

fn pinned(p: &Path) -> bool {
    PINNED.lock().unwrap_or_else(|e| e.into_inner()).contains_key(p)
}

/// Where the program writes error-level lines.
pub type ErrorLog = fn(&str);
static ERROR_LOG: OnceLock<ErrorLog> = OnceLock::new();

/// Called once by the daemon, so a damaged index is reported in its log.
pub fn set_error_log(f: ErrorLog) {
    let _ = ERROR_LOG.set(f);
}

fn log_error(message: &str) {
    match ERROR_LOG.get() {
        Some(log) => log(message),
        None => eprintln!("asagiri: {message}"),
    }
}

/// The name of every image record in an index, damaged or not, including a
/// record cut short after its name: what a person needs to know was lost.
/// A record's `name` is its first field, so only a `"name"` right after a
/// record's `{` (itself after `[` or `,`) counts, not a label called name.
fn record_names(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let before = |end: usize| text[..end].trim_end().chars().next_back();
    let mut names = Vec::new();
    for (at, _) in text.match_indices("\"name\"") {
        let brace = text[..at].trim_end().len();
        if before(brace) != Some('{') || !matches!(before(brace - 1), Some('[' | ',')) {
            continue;
        }
        let Some(value) = text[at + 6..].trim_start().strip_prefix(':') else { continue };
        if let Some(Ok(name)) = serde_json::Deserializer::from_str(value).into_iter::<String>().next() {
            names.push(name);
        }
    }
    names
}

/// The images a damaged index held that are not in `images`.
fn missing(bytes: &[u8], images: &[Image]) -> Vec<String> {
    let mut names = record_names(bytes);
    names.retain(|n| !images.iter().any(|i| &i.name == n));
    names.dedup();
    names
}

/// The copies of damaged indexes kept beside `images.json`, and the images
/// they name that the index no longer has. See [`Store::index_damage`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexDamage {
    pub copies: Vec<PathBuf>,
    pub missing: Vec<String>,
}

/// The filesystem-safe hexadecimal part of a SHA-256 digest.
pub fn digest_hex(digest: &str) -> io::Result<&str> {
    let h = digest.strip_prefix("sha256:").unwrap_or_default();
    if h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("invalid sha256 digest {digest:?}")));
    }
    Ok(h)
}

impl Store {
    /// The data directory: `ASAGIRI_DATA_DIR` if set, else the folder chosen
    /// in Settings → Storage (`~/.asagiri/storage.json`, see
    /// [`crate::storage`]), else [`Store::os_default_root`]. A chosen folder
    /// without its marker (a drive that isn't connected) is an error that
    /// [`crate::storage::unavailable`] recognises, never a fresh folder.
    pub fn default_root() -> io::Result<PathBuf> {
        if let Some(dir) = std::env::var_os("ASAGIRI_DATA_DIR") {
            return Ok(PathBuf::from(dir));
        }
        crate::storage::resolve(crate::storage::read()?, Self::os_default_root()?)
    }

    /// The per-user data directory when nothing else is chosen:
    /// `~/Library/Application Support/Asagiri` on macOS, `$XDG_DATA_HOME/asagiri`
    /// (or `~/.local/share/asagiri`) elsewhere.
    pub fn os_default_root() -> io::Result<PathBuf> {
        let home = std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| io::Error::other("HOME is not set"))?;
        Ok(if cfg!(target_os = "macos") {
            home.join("Library/Application Support/Asagiri")
        } else if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            PathBuf::from(xdg).join("asagiri")
        } else {
            home.join(".local/share/asagiri")
        })
    }

    pub fn open(root: impl Into<PathBuf>) -> io::Result<Store> {
        let root = root.into();
        fs::create_dir_all(root.join("blobs/sha256"))?;
        fs::create_dir_all(root.join("tmp"))?;
        Ok(Store { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Retained originals from index repairs, including repairs before a daemon restart.
    pub fn image_index_backups(&self) -> io::Result<Vec<PathBuf>> {
        let mut paths = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with("images.json.corrupt.") && entry.file_type()?.is_file() {
                paths.push(entry.path());
            }
        }
        paths.sort();
        Ok(paths)
    }

    /// An archive's unverified and unselected blobs stay outside the live store.
    pub(crate) fn stage_archive(&self) -> io::Result<ArchiveStage> {
        loop {
            let path = self.root.join("tmp").join(format!(
                "archive.{}.{}", std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => {
                    let stage = ArchiveStage(Store { root: path });
                    fs::create_dir_all(stage.0.root.join("blobs/sha256"))?;
                    fs::create_dir(stage.0.root.join("tmp"))?;
                    return Ok(stage);
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }

    /// Keep immutable blob data available to an export, even after a different
    /// process unlinks the image. Hold the index lock only while making links.
    pub(crate) fn snapshot_blobs(&self, images: &[Image]) -> io::Result<ArchiveStage> {
        let stage = self.stage_archive()?;
        let _index = self.lock_index()?;
        let mut linked = std::collections::HashSet::new();
        for image in images {
            for digest in std::iter::once(&image.config_digest).chain(image.layers.iter().map(|layer| &layer.digest)) {
                if linked.insert(digest) {
                    fs::hard_link(self.blob_path(digest)?, stage.0.blob_path(digest)?)?;
                }
            }
        }
        Ok(stage)
    }

    /// An image config, read whole for parsing. Configs are small JSON; a
    /// registry could serve a huge blob under that name, so anything over
    /// `MAX_CONFIG` is refused rather than loaded into memory.
    pub fn read_config(&self, digest: &str) -> std::io::Result<Vec<u8>> {
        let path = self.blob_path(digest)?;
        let len = std::fs::metadata(&path)?.len();
        if len > MAX_CONFIG {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, format!("image config {digest} is {len} bytes; the limit is {MAX_CONFIG}")));
        }
        std::fs::read(path)
    }

    pub fn blob_path(&self, digest: &str) -> io::Result<PathBuf> {
        Ok(self.root.join("blobs/sha256").join(digest_hex(digest)?))
    }

    /// True if the blob is present with the expected size. Blobs are only
    /// renamed into place after their digest was verified, so presence is proof.
    pub fn has_blob(&self, digest: &str, size: u64) -> bool {
        self.blob_path(digest).is_ok_and(|p| fs::metadata(p).is_ok_and(|m| m.len() == size))
    }

    pub fn blob_writer(&self, digest: &str) -> io::Result<BlobWriter> {
        let tmp = self.root.join("tmp").join(format!("{}.{}.{}", digest_hex(digest)?, std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
        Ok(BlobWriter {
            file: File::create(&tmp)?,
            hasher: Sha256::new(),
            tmp,
            dest: self.blob_path(digest)?,
            expected: digest.to_owned(),
            written: 0,
        })
    }

    /// A writer for a blob whose digest is not known yet (`docker load`):
    /// it is named after what was written once `finish` is called.
    pub fn ingest(&self) -> io::Result<Ingest> {
        let tmp = self.root.join("tmp").join(format!("ingest.{}.{}", std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
        Ok(Ingest { file: File::create(&tmp)?, hasher: Sha256::new(), tmp, root: self.root.clone(), written: 0 })
    }

    /// The image index. One with stale bytes after a complete array is
    /// repaired first, see `Store::read_or_repair_index`.
    pub fn images(&self) -> io::Result<Vec<Image>> {
        match self.read_index() {
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                let _index = self.lock_index()?;
                self.read_or_repair_index()
            }
            result => result,
        }
    }

    fn read_index(&self) -> io::Result<Vec<Image>> {
        match fs::read(self.root.join("images.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// Separate handles, including another process using this store, share
    /// one lock for the entire read/modify/replace operation.
    fn lock_index(&self) -> io::Result<File> {
        let file = File::options().read(true).write(true).create(true).truncate(false).open(self.root.join("images.lock"))?;
        file.lock()?;
        Ok(file)
    }

    /// Called under the index lock. Old concurrent writers could leave the
    /// tail of a longer document after a complete array. Recover only that
    /// complete, typed array, and preserve every original byte in a backup.
    fn read_or_repair_index(&self) -> io::Result<Vec<Image>> {
        let path = self.root.join("images.json");
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        match serde_json::from_slice(&bytes) {
            Ok(images) => Ok(images),
            Err(error) => {
                let mut records = serde_json::Deserializer::from_slice(&bytes).into_iter::<Vec<Image>>();
                let Some(Ok(images)) = records.next() else {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{}: {error}; the original index is unchanged", path.display())));
                };
                let backup = self.root.join(format!("images.json.corrupt.{}.{}", std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
                let mut file = File::options().write(true).create_new(true).open(&backup)?;
                file.write_all(&bytes)?;
                file.sync_all()?;
                self.write_index(&images)?;
                let lost = missing(&bytes, &images);
                let lost = if lost.is_empty() {
                    String::new()
                } else {
                    format!("; dropped from the list: {} (their layers are kept while the backup is)", lost.join(", "))
                };
                log_error(&format!("recovered the image index; the original is saved at {}{lost}", backup.display()));
                Ok(images)
            }
        }
    }

    /// The `images.json.corrupt.*` backups kept beside the index (see
    /// [`Store::image_index_backups`]), and the images they name that it no
    /// longer lists; `None` with no backup. While a backup is kept, the
    /// layers of the images it may still hold are not someone else's to
    /// delete: the daemon keeps every unpacked layer and says so in
    /// `docker info`. Removing the backups ends it.
    pub fn index_damage(&self) -> io::Result<Option<IndexDamage>> {
        // Read first: a repairable index is backed up by this very read.
        let images = self.images()?;
        let copies = self.image_index_backups()?;
        if copies.is_empty() {
            return Ok(None);
        }
        let mut names = Vec::new();
        for c in &copies {
            for n in missing(&fs::read(c).unwrap_or_default(), &images) {
                if !names.contains(&n) {
                    names.push(n);
                }
            }
        }
        Ok(Some(IndexDamage { copies, missing: names }))
    }

    pub fn find(&self, name: &str) -> io::Result<Option<Image>> {
        let r = Reference::parse(name).ok();
        Ok(self.images()?.into_iter().find(|i| i.name == name || i.digest == name || r.as_ref().is_some_and(|r| i.matches(r))))
    }

    /// Existing indexes predate cached labels. Read their immutable config
    /// instead of silently treating a previously pulled image as unlabelled.
    pub fn image_labels(&self, image: &Image) -> io::Result<serde_json::Value> {
        if image.config.labels.is_some() {
            return Ok(image.config.labels_json());
        }
        let stored: serde_json::Value = serde_json::from_slice(&self.read_config(&image.config_digest)?)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let labels = stored["config"]["Labels"].as_object().map(|labels| labels.iter()
            .filter(|(_, value)| value.is_string()).map(|(key, value)| (key.clone(), value.clone()))
            .collect::<serde_json::Map<_, _>>()).unwrap_or_default();
        Ok(if labels.is_empty() { serde_json::Value::Null } else { labels.into() })
    }

    /// Adds or replaces a name, retaining a displaced image's config by ID.
    pub fn put_image(&self, image: Image) -> io::Result<()> {
        let _index = self.lock_index()?;
        let mut images = self.read_or_repair_index()?;
        Self::update_image_index(&mut images, image);
        self.write_index(&images)
    }

    /// Publish the selected blobs and all archive records under the index lock.
    pub(crate) fn publish_archive(&self, stage: &Store, loaded: &[Image]) -> io::Result<()> {
        let _index = self.lock_index()?;
        let mut images = self.read_or_repair_index()?;
        for image in loaded {
            for digest in std::iter::once(&image.config_digest).chain(image.layers.iter().map(|l| &l.digest)) {
                let dest = self.blob_path(digest)?;
                if !dest.try_exists()? {
                    fs::rename(stage.blob_path(digest)?, dest)?;
                }
            }
            Self::update_image_index(&mut images, image.clone());
        }
        self.write_index(&images)
    }

    fn update_image_index(images: &mut Vec<Image>, image: Image) {
        let displaced = images.iter().find(|i| i.name == image.name && i.config_digest != image.config_digest).cloned();
        // A config that gains a name no longer needs its dangling record.
        images.retain(|i| i.name != image.name && !(i.name == i.config_digest && i.config_digest == image.config_digest));
        if let Some(old) = displaced
            && !images.iter().any(|i| i.config_digest == old.config_digest)
        {
            // Containers still refer to this config and its layers. Existing
            // aliases retain their registry provenance; without one, keep an
            // untagged record. tagged() clears digests belonging to the former
            // repository instead of attributing them to the hash-only name.
            images.push(old.tagged(old.config_digest.clone()));
        }
        images.push(image);
    }

    /// Records the manifest a push of `name` left in its registry, so
    /// RepoDigests names what the registry has, as Docker's does: deploy tools
    /// pin to it. Every tag of the image in that repository gets it, as there.
    /// Not if `name` became another image during the push.
    pub fn set_pushed(&self, name: &str, config_digest: &str, digest: &str) -> io::Result<()> {
        let _index = self.lock_index()?;
        let mut images = self.read_or_repair_index()?;
        let Some(repo) = images.iter().find(|i| i.name == name && i.config_digest == config_digest).map(|i| i.repo().to_owned()) else { return Ok(()) };
        for i in images.iter_mut().filter(|i| i.config_digest == config_digest && i.repo() == repo) {
            // Publishing one tag does not publish the other local names.
            // Preserve that distinction independently of RepoDigests.
            i.local_tag = i.name != name && (i.local_tag || i.repo_digest().is_none());
            i.digest = digest.to_owned();
            i.index_digest = None;
        }
        self.write_index(&images)
    }

    /// Keeps the blob `digest` from deletion while the pin lives. Pin first,
    /// then check the blob is there: a pin taken after the check could miss
    /// a removal in between.
    pub fn pin(&self, digest: &str) -> Pin {
        match self.blob_path(digest) {
            Ok(p) => Pin::take(p),
            Err(_) => Pin(None),
        }
    }

    /// Removes the image and deletes blobs no remaining image uses and
    /// nothing holds ([`Store::pin`]).
    pub fn remove_image(&self, name: &str) -> io::Result<Option<Image>> {
        let _index = self.lock_index()?;
        let mut images = self.read_or_repair_index()?;
        let Some(pos) = images.iter().position(|i| i.name == name) else { return Ok(None) };
        let removed = images.remove(pos);
        self.write_index(&images)?;
        self.delete_unused_image_blobs(std::slice::from_ref(&removed), &images, &[]);
        Ok(Some(removed))
    }

    /// Removes references to one resolved image in a single index update.
    /// A named removal also checks the config, so a concurrently moved tag
    /// cannot cause an unrelated image to be removed.
    pub fn remove_image_references(&self, config_digest: &str, name: Option<&str>) -> io::Result<Vec<Image>> {
        self.remove_image_references_retaining(config_digest, name, false, &[])
    }

    /// Containers keep their blobs after a forced image deletion. Untagging
    /// the last reference of a running container also keeps a dangling image.
    /// Reference removal and that replacement share one index transaction.
    pub fn remove_image_references_retaining(&self, config_digest: &str, name: Option<&str>, keep_image: bool, retained_blobs: &[String]) -> io::Result<Vec<Image>> {
        let _index = self.lock_index()?;
        let (removed, mut images): (Vec<_>, Vec<_>) = self.read_or_repair_index()?.into_iter()
            .partition(|i| i.config_digest == config_digest && name.is_none_or(|name| i.name == name));
        if !removed.is_empty() {
            if keep_image && !images.iter().any(|i| i.config_digest == config_digest) {
                images.push(removed[0].tagged(config_digest.to_owned()));
            }
            self.write_index(&images)?;
            self.delete_unused_image_blobs(&removed, &images, retained_blobs);
        }
        Ok(removed)
    }

    /// The image-index lock remains held until shared blobs are accounted for.
    fn delete_unused_image_blobs(&self, removed: &[Image], images: &[Image], retained_blobs: &[String]) {
        let in_use = |d: &str| retained_blobs.iter().any(|used| used == d)
            || images.iter().any(|i| i.referenced_digests().any(|r| r == d));
        for image in removed {
            for d in image.referenced_digests() {
                if !in_use(d) {
                    self.remove_unpinned(d);
                }
            }
        }
    }

    /// Reclaims the supplied blobs after their last container has gone.
    /// Concurrent image writers share the lock; unrelated blobs are untouched.
    pub fn release_blobs(&self, candidates: &[String], retained_blobs: &[String]) -> io::Result<()> {
        let _index = self.lock_index()?;
        let images = self.read_or_repair_index()?;
        for digest in candidates {
            if !retained_blobs.contains(digest)
                && !images.iter().any(|i| i.referenced_digests().any(|r| r == digest))
            {
                self.remove_unpinned(digest);
            }
        }
        Ok(())
    }

    /// Deletes the blob `digest` if no image uses it and nothing holds it,
    /// as [`Store::remove_image`] deletes the blobs it frees: for a writer
    /// that put a blob in that nothing came to name.
    pub fn remove_if_unused(&self, digest: &str) -> io::Result<()> {
        let _index = self.lock_index()?;
        let images = self.read_or_repair_index()?;
        if !images.iter().any(|i| i.referenced_digests().any(|r| r == digest)) {
            self.remove_unpinned(digest);
        }
        Ok(())
    }

    /// The hold check and the delete under the blob lock, which a writer's
    /// pin and rename take too ([`Ingest::finish_pinned`]): a blob written
    /// or found again by a writer between the two is never deleted.
    fn remove_unpinned(&self, digest: &str) {
        let Ok(path) = self.blob_path(digest) else { return };
        let _one = BLOB_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if !pinned(&path) {
            let _ = fs::remove_file(path);
        }
    }

    // Called only while the image-index lock is held. Readers see either the
    // previous complete index or this complete replacement after rename.
    fn write_index(&self, images: &[Image]) -> io::Result<()> {
        let tmp = self.root.join(format!("tmp/images.{}.{}.json", std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
        let bytes = serde_json::to_vec_pretty(images).map_err(io::Error::other)?;
        let result = (|| {
            let mut file = File::options().write(true).create_new(true).open(&tmp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::rename(&tmp, self.root.join("images.json"))
        })();
        if result.is_err() { let _ = fs::remove_file(&tmp); }
        result
    }
}

#[derive(Debug)]
pub(crate) struct ArchiveStage(pub(crate) Store);

impl Drop for ArchiveStage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.root());
    }
}

/// Writes a blob to a temporary file, hashing as it goes, and only moves it
/// into the store if the digest matches.
#[derive(Debug)]
pub struct BlobWriter {
    file: File,
    hasher: Sha256,
    tmp: PathBuf,
    dest: PathBuf,
    expected: String,
    written: u64,
}

impl Write for BlobWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.file.write(buf)?;
        self.hasher.update(&buf[..n]);
        self.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl BlobWriter {
    /// Verifies the digest and publishes the blob. Returns bytes written.
    pub fn finish(mut self) -> io::Result<u64> {
        let actual = format!("sha256:{}", hex(&std::mem::take(&mut self.hasher).finalize()));
        if actual != self.expected {
            let _ = fs::remove_file(&self.tmp);
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("digest mismatch: expected {}, got {actual}", self.expected),
            ));
        }
        self.file.sync_all()?;
        fs::rename(&self.tmp, &self.dest)?;
        Ok(self.written)
    }
}

impl Drop for BlobWriter {
    fn drop(&mut self) {
        // A writer dropped without finish() leaves no partial blob behind.
        // After a successful finish() the tmp path no longer exists.
        let _ = fs::remove_file(&self.tmp);
    }
}

/// See [`Store::ingest`].
#[derive(Debug)]
pub struct Ingest {
    file: File,
    hasher: Sha256,
    tmp: PathBuf,
    root: PathBuf,
    written: u64,
}

impl Write for Ingest {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.file.write(buf)?;
        self.hasher.update(&buf[..n]);
        self.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Ingest {
    /// Publishes the blob under its digest. Returns (digest, size).
    pub fn finish(mut self) -> io::Result<(String, u64)> {
        let hex = hex(&std::mem::take(&mut self.hasher).finalize());
        self.file.sync_all()?;
        fs::rename(&self.tmp, self.root.join("blobs/sha256").join(&hex))?;
        Ok((format!("sha256:{hex}"), self.written))
    }

    /// As [`Ingest::finish`], the blob held ([`Store::pin`]) from before
    /// it is in place: a removal of the last image using a blob of the same
    /// digest cannot delete it between the rename and the writer recording
    /// an image that names it (`docker load`).
    pub fn finish_pinned(mut self) -> io::Result<(String, u64, Pin)> {
        let hex = hex(&std::mem::take(&mut self.hasher).finalize());
        self.file.sync_all()?;
        let dest = self.root.join("blobs/sha256").join(&hex);
        let _one = BLOB_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let pin = Pin::take(dest.clone());
        fs::rename(&self.tmp, &dest)?;
        Ok((format!("sha256:{hex}"), self.written, pin))
    }
}

impl Drop for Ingest {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.tmp);
    }
}

pub fn sha256_digest(bytes: &[u8]) -> String {
    format!("sha256:{}", hex(&Sha256::digest(bytes)))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 15) as usize] as char);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index_image(name: String) -> Image {
        Image { mirror: None,
            name, digest: format!("sha256:{}", "1".repeat(64)), config_digest: format!("sha256:{}", "2".repeat(64)),
            index_digest: None, local_tag: true, layers: Vec::new(), size: 0, platform: "linux/arm64".into(),
            created: String::new(), pulled_at: 0, config: RunConfig::default(),
        }
    }

    fn retention_store() -> Store {
        let root = std::env::temp_dir().join(format!("asagiri-image-retention-{}-{}", std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
        Store::open(root).unwrap()
    }

    fn retention_image(store: &Store, arch: &str) -> Image {
        let ingest = |bytes: &[u8]| {
            let mut writer = store.ingest().unwrap();
            writer.write_all(bytes).unwrap();
            writer.finish().unwrap()
        };
        let config = format!(r#"{{"architecture":"{arch}","os":"linux","config":{{}}}}"#);
        let (config_digest, _) = ingest(config.as_bytes());
        let layers: Vec<_> = [b"shared-layer".as_slice(), arch.as_bytes()].into_iter().map(|bytes| {
            let (digest, size) = ingest(bytes);
            Layer { digest, size, media_type: "application/vnd.oci.image.layer.v1.tar".into() }
        }).collect();
        Image { mirror: None,
            name: "registry.example/java:17".into(),
            digest: sha256_digest(format!("manifest-{arch}").as_bytes()),
            index_digest: Some(sha256_digest(b"multiarch-index")),
            local_tag: false,
            config_digest,
            size: layers.iter().map(|l| l.size).sum(),
            layers,
            platform: format!("linux/{arch}"),
            created: String::new(),
            pulled_at: 1,
            config: RunConfig::default(),
        }
    }

    #[test]
    fn retention_tag_move_keeps_old_identity_and_shared_blobs() {
        let store = retention_store();
        let old = retention_image(&store, "amd64");
        let new = retention_image(&store, "arm64");
        store.put_image(old.clone()).unwrap();
        store.put_image(new.clone()).unwrap();
        assert_eq!(store.find(&new.name).unwrap(), Some(new.clone()));
        let retained = store.find(&old.config_digest).unwrap().expect("a displaced image ID must remain inspectable");
        assert_eq!(retained.platform, old.platform);
        assert_eq!(retained.layers, old.layers);
        assert_eq!(retained.config, old.config);
        assert_eq!(retained.name, old.config_digest);
        assert_eq!(retained.repo_digest(), None, "a hash-only name must not invent a repository digest");
        assert_eq!(retained.digest, old.config_digest);
        assert_eq!(retained.index_digest, None);
        assert!(retained.local_tag);
        let config: serde_json::Value = serde_json::from_slice(&store.read_config(&old.config_digest).unwrap()).unwrap();
        assert_eq!(config["architecture"], "amd64");
        store.remove_image(&new.name).unwrap();
        for layer in &old.layers {
            assert!(store.has_blob(&layer.digest, layer.size), "retained image layer was removed");
        }
        assert!(!store.blob_path(&new.config_digest).unwrap().exists());
        assert!(!store.blob_path(&new.layers[1].digest).unwrap().exists());
        store.remove_image(&old.config_digest).unwrap();
        assert!(store.images().unwrap().is_empty());
        assert!(!store.blob_path(&old.config_digest).unwrap().exists());
        for layer in &old.layers {
            assert!(!store.blob_path(&layer.digest).unwrap().exists());
        }
        fs::remove_dir_all(store.root()).unwrap();
    }

    #[test]
    fn removal_by_config_drops_all_its_references_and_preserves_shared_blobs() {
        let store = retention_store();
        let mut image = retention_image(&store, "amd64");
        image.name = format!("registry.example/java@{}", image.digest);
        let alias = image.tagged("registry.example/java:kept".into());
        let other_alias = image.tagged("backup.example/java:kept".into());
        let unrelated = retention_image(&store, "arm64").tagged("registry.example/other:kept".into());
        for row in [&image, &alias, &other_alias, &unrelated] {
            store.put_image(row.clone()).unwrap();
        }
        let removed = store.remove_image_references(&image.config_digest, None).unwrap();
        assert_eq!(removed.len(), 3);
        assert!(removed.iter().all(|row| row.config_digest == image.config_digest));
        assert_eq!(store.images().unwrap(), vec![unrelated.clone()]);
        assert_eq!(Store::open(store.root()).unwrap().images().unwrap(), vec![unrelated.clone()]);
        assert!(!store.blob_path(&image.config_digest).unwrap().exists());
        assert!(!store.blob_path(&image.layers[1].digest).unwrap().exists());
        assert!(store.blob_path(&unrelated.config_digest).unwrap().exists());
        for layer in &unrelated.layers {
            assert!(store.has_blob(&layer.digest, layer.size), "an unrelated image still needs this blob");
        }
        fs::remove_dir_all(store.root()).unwrap();
    }

    #[test]
    fn removal_by_reference_preserves_the_other_alias_and_its_blobs() {
        let store = retention_store();
        let image = retention_image(&store, "amd64");
        let alias = image.tagged("registry.example/java:kept".into());
        store.put_image(image.clone()).unwrap();
        store.put_image(alias.clone()).unwrap();
        assert_eq!(store.remove_image_references(&image.config_digest, Some(&image.name)).unwrap(), vec![image.clone()]);
        assert_eq!(store.images().unwrap(), vec![alias]);
        assert!(store.blob_path(&image.config_digest).unwrap().exists());
        for layer in &image.layers {
            assert!(store.has_blob(&layer.digest, layer.size));
        }
        fs::remove_dir_all(store.root()).unwrap();
    }

    #[test]
    fn removal_does_not_delete_a_tag_reassigned_to_another_image() {
        let store = retention_store();
        let old = retention_image(&store, "amd64");
        let new = retention_image(&store, "arm64");
        store.put_image(old.clone()).unwrap();
        store.put_image(new.clone()).unwrap();
        let before = store.images().unwrap();
        assert!(store.remove_image_references(&old.config_digest, Some(&old.name)).unwrap().is_empty());
        assert_eq!(store.images().unwrap(), before);
        assert_eq!(store.find(&new.name).unwrap(), Some(new));
        assert!(store.blob_path(&old.config_digest).unwrap().exists());
        fs::remove_dir_all(store.root()).unwrap();
    }

    #[test]
    fn removal_retains_container_data_until_the_last_owner_releases_it() {
        let store = retention_store();
        let image = retention_image(&store, "amd64");
        store.put_image(image.clone()).unwrap();
        let blobs: Vec<_> = std::iter::once(image.config_digest.clone()).chain(image.layers.iter().map(|l| l.digest.clone())).collect();
        let removed = store.remove_image_references_retaining(&image.config_digest, None, false, &blobs).unwrap();
        assert_eq!(removed, [image]);
        assert!(store.images().unwrap().is_empty());
        store.release_blobs(&blobs, &blobs).unwrap();
        for digest in &blobs {
            assert!(store.blob_path(digest).unwrap().exists(), "another container still owns this blob");
        }
        store.release_blobs(&blobs, &[]).unwrap();
        for digest in &blobs {
            assert!(!store.blob_path(digest).unwrap().exists());
        }
        fs::remove_dir_all(store.root()).unwrap();
    }

    #[test]
    fn removal_of_the_last_tag_can_retain_a_dangling_running_image() {
        let store = retention_store();
        let image = retention_image(&store, "amd64");
        store.put_image(image.clone()).unwrap();
        let removed = store.remove_image_references_retaining(&image.config_digest, Some(&image.name), true, &[]).unwrap();
        assert_eq!(removed.as_slice(), std::slice::from_ref(&image));
        let remaining = store.images().unwrap();
        assert_eq!(remaining, [image.tagged(image.config_digest.clone())]);
        assert!(remaining[0].repo_tag().is_none() && remaining[0].repo_digest().is_none());
        assert!(store.blob_path(&image.config_digest).unwrap().exists());
        for layer in &image.layers {
            assert!(store.has_blob(&layer.digest, layer.size));
        }
        fs::remove_dir_all(store.root()).unwrap();
    }

    #[test]
    fn retention_existing_alias_keeps_its_registry_provenance() {
        let store = retention_store();
        let old = retention_image(&store, "amd64");
        let alias = old.tagged("registry.example/java:retained".into());
        let new = retention_image(&store, "arm64");
        store.put_image(old.clone()).unwrap();
        store.put_image(alias.clone()).unwrap();
        store.put_image(new.clone()).unwrap();
        let images = store.images().unwrap();
        assert_eq!(images.len(), 2, "an existing alias already retains the old config");
        assert_eq!(store.find(&alias.name).unwrap(), Some(alias.clone()));
        assert_eq!(alias.repo_digest(), old.repo_digest());
        assert!(images.iter().all(|i| i.name != i.config_digest));
        assert_eq!(store.find(&new.name).unwrap(), Some(new));
        fs::remove_dir_all(store.root()).unwrap();
    }

    #[test]
    fn retention_same_config_refresh_does_not_create_dangling_copy() {
        let store = retention_store();
        let old = retention_image(&store, "amd64");
        store.put_image(old.clone()).unwrap();
        let updated = Image { pulled_at: 2, ..old };
        store.put_image(updated.clone()).unwrap();
        assert_eq!(store.images().unwrap(), vec![updated]);
        fs::remove_dir_all(store.root()).unwrap();
    }

    #[test]
    fn retention_moving_tag_back_removes_redundant_dangling_copy() {
        let store = retention_store();
        let first = retention_image(&store, "amd64");
        let second = retention_image(&store, "arm64");
        store.put_image(first.clone()).unwrap();
        store.put_image(second.clone()).unwrap();
        store.put_image(first.clone()).unwrap();
        store.put_image(first.clone()).unwrap();
        let images = store.images().unwrap();
        assert_eq!(images.len(), 2);
        assert_eq!(images.iter().filter(|i| i.config_digest == first.config_digest).count(), 1);
        assert_eq!(store.find(&first.name).unwrap(), Some(first.clone()));
        assert_eq!(store.find(&second.config_digest).unwrap().unwrap().platform, second.platform);
        assert_eq!(store.find(&first.name).unwrap().unwrap().repo_digest(), first.repo_digest());
        fs::remove_dir_all(store.root()).unwrap();
    }

    #[test]
    fn retention_tagging_an_untagged_image_replaces_its_dangling_record() {
        let store = retention_store();
        let named = retention_image(&store, "amd64");
        store.put_image(named.tagged(named.config_digest.clone())).unwrap();
        store.put_image(named.clone()).unwrap();
        assert_eq!(store.images().unwrap(), vec![named]);
        fs::remove_dir_all(store.root()).unwrap();
    }

    #[test]
    fn retention_concurrent_tag_replacement_keeps_every_config() {
        let store = retention_store();
        let images: Vec<_> = (0..8).map(|n| retention_image(&store, &format!("platform-{n}"))).collect();
        let barrier = std::sync::Barrier::new(images.len());
        std::thread::scope(|scope| {
            for image in images.iter().cloned() {
                let (root, barrier) = (store.root(), &barrier);
                scope.spawn(move || {
                    let handle = Store::open(root).unwrap();
                    barrier.wait();
                    handle.put_image(image).unwrap();
                });
            }
        });
        let indexed = store.images().unwrap();
        assert_eq!(indexed.len(), images.len());
        for image in &images {
            assert_eq!(indexed.iter().filter(|i| i.config_digest == image.config_digest).count(), 1);
        }
        assert_eq!(indexed.iter().filter(|i| i.name == images[0].name).count(), 1);
        fs::remove_dir_all(store.root()).unwrap();
    }

    #[test]
    fn independent_store_handles_preserve_concurrent_updates_and_shorter_rewrites() {
        let root = std::env::temp_dir().join(format!("asagiri-store-concurrent-{}-{}", std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
        let store = Store::open(&root).unwrap();
        let start = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            for worker in 0..8 {
                let (root, start) = (&root, &start);
                scope.spawn(move || {
                    let store = Store::open(root).unwrap();
                    start.wait();
                    for n in 0..8 {
                        let name = format!("worker-{worker}:tag-{n}");
                        let mut image = index_image(name.clone());
                        image.config.env = vec!["LONG=".to_owned() + &"x".repeat(1024)];
                        store.put_image(image).unwrap();
                        store.put_image(index_image(name)).unwrap();
                        assert!(!store.images().unwrap().is_empty());
                    }
                });
            }
        });
        let images = store.images().unwrap();
        assert_eq!(images.len(), 64, "no completed tag may be lost to another writer");
        assert!(images.iter().all(|i| i.config.env.is_empty()));
        assert_eq!(fs::read_dir(root.join("tmp")).unwrap().count(), 0);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_complete_index_with_stale_trailing_bytes_is_backed_up_and_recovered() {
        let root = std::env::temp_dir().join(format!("asagiri-store-recover-{}-{}", std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
        let store = Store::open(&root).unwrap();
        let mut corrupt = serde_json::to_vec(&vec![index_image("recovered:latest".into())]).unwrap();
        corrupt.extend_from_slice(b",\n      \"user\": \"\"\n    }\n  }\n]");
        fs::write(root.join("images.json"), &corrupt).unwrap();
        assert_eq!(store.images().unwrap()[0].name, "recovered:latest");
        let backups: Vec<_> = fs::read_dir(&root).unwrap().map(Result::unwrap)
            .filter(|e| e.file_name().to_string_lossy().starts_with("images.json.corrupt.")).collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(Store::open(&root).unwrap().image_index_backups().unwrap(), [backups[0].path()]);
        assert_eq!(fs::read(backups[0].path()).unwrap(), corrupt);
        store.put_image(index_image("new:latest".into())).unwrap();
        assert_eq!(store.images().unwrap().len(), 2);
        // Incomplete records cannot be reconstructed safely; never erase them.
        fs::write(root.join("images.json"), b"[{\"name\":\"incomplete").unwrap();
        assert_eq!(store.put_image(index_image("refused:latest".into())).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read(root.join("images.json")).unwrap(), b"[{\"name\":\"incomplete");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn image_index_lock_serializes_processes() {
        const CHILD_ROOT: &str = "ASAGIRI_IMAGE_LOCK_TEST_ROOT";
        if let Some(root) = std::env::var_os(CHILD_ROOT) {
            let store = Store::open(root).unwrap();
            let _lock = store.lock_index().unwrap();
            fs::write(store.root.join("child-acquired"), b"locked").unwrap();
            return;
        }
        let root = std::env::temp_dir().join(format!("asagiri-store-process-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let store = Store::open(&root).unwrap();
        let lock = store.lock_index().unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "store::tests::image_index_lock_serializes_processes"])
            .env(CHILD_ROOT, &root).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(child.try_wait().unwrap().is_none(), "child acquired a held index lock");
        assert!(!root.join("child-acquired").exists());
        drop(lock);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(status.success());
                break;
            }
            if std::time::Instant::now() >= deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("child did not acquire released index lock");
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(root.join("child-acquired").is_file());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn concurrent_image_writers_preserve_each_image() {
        let root = std::env::temp_dir().join(format!("asagiri-store-concurrent-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        Store::open(&root).unwrap();
        let barrier = std::sync::Barrier::new(16);
        std::thread::scope(|scope| {
            let mut writers = Vec::new();
            for writer in 0..16 {
                let root = &root;
                let barrier = &barrier;
                writers.push(scope.spawn(move || {
                    let store = Store::open(root).unwrap();
                    barrier.wait();
                    for version in 0..8 {
                        store.put_image(Image { mirror: None,
                            name: format!("writer-{writer}:{version}"),
                            digest: format!("sha256:{writer:064x}"),
                            index_digest: None,
                            local_tag: false,
                            config_digest: format!("sha256:{:064x}", writer * 8 + version),
                            layers: Vec::new(), size: 0, platform: "linux/amd64".into(),
                            created: String::new(), pulled_at: 0, config: RunConfig::default(),
                        })?;
                    }
                    Ok::<_, io::Error>(())
                }));
            }
            let results: Vec<_> = writers.into_iter().map(|writer| writer.join().unwrap()).collect();
            assert!(results.iter().all(Result::is_ok), "index writes failed: {results:?}");
        });
        let images = Store::open(&root).unwrap().images().unwrap();
        assert_eq!(images.len(), 128, "concurrent commits lost image entries");
        fs::remove_dir_all(root).unwrap();
    }

    /// A blob something still uses (a save, a push, a load not yet
    /// recorded) outlives the removal of the image that named it.
    #[test]
    fn a_pinned_blob_outlives_the_removal_of_its_image() {
        let root = std::env::temp_dir().join(format!("asagiri-store-pin-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let store = Store::open(&root).unwrap();
        let mut ingest = store.ingest().unwrap();
        ingest.write_all(b"a layer a save is sending").unwrap();
        let (layer, size) = ingest.finish().unwrap();
        let image = |name: &str| Image { mirror: None,
            name: name.into(),
            digest: "sha256:manifest".into(),
            index_digest: None,
            local_tag: false,
            config_digest: format!("sha256:{}", "3".repeat(64)),
            layers: vec![Layer { digest: layer.clone(), size, media_type: "application/vnd.oci.image.layer.v1.tar".into() }],
            size,
            platform: "linux/amd64".into(),
            created: String::new(),
            pulled_at: 0,
            config: RunConfig::default(),
        };
        store.put_image(image("a:1")).unwrap();
        let pin = store.pin(&layer);
        store.remove_image("a:1").unwrap();
        assert!(store.has_blob(&layer, size), "something still holds it");
        drop(pin);
        store.put_image(image("b:1")).unwrap();
        store.remove_image("b:1").unwrap();
        assert!(!store.has_blob(&layer, size), "no one holds it any more");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejects_paths_instead_of_digests() {
        let root = std::env::temp_dir().join(format!("asagiri-store-path-test-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let outside = root.with_extension("outside");
        fs::write(&outside, b"do not touch").unwrap();
        let path = outside.to_string_lossy().into_owned();
        assert!(store.blob_path(&path).is_err());
        assert!(store.blob_path("sha256:../outside").is_err());
        assert!(!store.has_blob(&path, 12));
        assert!(store.blob_writer(&path).is_err());
        assert!(store.read_config(&path).is_err());

        let image = Image { mirror: None,
            name: "malicious:latest".into(),
            digest: "sha256:manifest".into(),
            index_digest: None,
            local_tag: false,
            config_digest: path.clone(),
            layers: vec![Layer { digest: path, size: 12, media_type: "application/vnd.oci.image.layer.v1.tar".into() }],
            size: 12,
            platform: "linux/amd64".into(),
            created: String::new(),
            pulled_at: 0,
            config: RunConfig::default(),
        };
        store.put_image(image).unwrap();
        store.remove_image("malicious:latest").unwrap();
        assert_eq!(fs::read(&outside).unwrap(), b"do not touch");
        fs::remove_dir_all(&root).unwrap();
        fs::remove_file(&outside).unwrap();
    }

    #[test]
    fn finds_a_pull_by_index_digest_by_either_digest() {
        let root = std::env::temp_dir().join(format!("asagiri-store-index-test-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let (index, manifest) = (format!("sha256:{}", "1".repeat(64)), format!("sha256:{}", "2".repeat(64)));
        let image = Image { mirror: None,
            name: format!("kindest/node@{index}"),
            digest: manifest.clone(),
            index_digest: Some(index.clone()),
            local_tag: false,
            config_digest: format!("sha256:{}", "3".repeat(64)),
            layers: Vec::new(),
            size: 0,
            platform: "linux/arm64".into(),
            created: String::new(),
            pulled_at: 0,
            config: RunConfig::default(),
        };
        assert_eq!(image.repo(), "kindest/node");
        assert_eq!(image.repo_digest(), Some(format!("kindest/node@{index}")));
        store.put_image(image).unwrap();
        for name in [format!("kindest/node@{index}"), format!("kindest/node:v1.37.0@{index}"), format!("kindest/node@{manifest}"), manifest.clone()] {
            assert!(store.find(&name).unwrap().is_some(), "{name}");
        }
        assert!(store.find(&format!("other/node@{index}")).unwrap().is_none());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn removes_raw_manifest_and_index_blobs_when_no_image_references_them() {
        let root = std::env::temp_dir().join(format!("asagiri-store-raw-manifest-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let store = Store::open(&root).unwrap();
        let put = |bytes: &[u8]| {
            let mut w = store.ingest().unwrap();
            w.write_all(bytes).unwrap();
            w.finish().unwrap()
        };
        let (cfg, cfg_sz) = put(b"{\"os\":\"linux\",\"architecture\":\"amd64\"}");
        let (man, man_sz) = put(b"{\"schemaVersion\":2,\"mediaType\":\"application/vnd.oci.image.manifest.v1+json\"}");
        let (idx, idx_sz) = put(b"{\"schemaVersion\":2,\"mediaType\":\"application/vnd.oci.image.index.v1+json\"}");
        let img = |name: &str| Image { mirror: None,
            name: name.into(),
            digest: man.clone(),
            index_digest: Some(idx.clone()),
            config_digest: cfg.clone(),
            layers: Vec::new(),
            size: 0,
            platform: "linux/amd64".into(),
            created: String::new(),
            pulled_at: 0,
            config: RunConfig::default(),
            local_tag: false,
        };
        store.put_image(img("app:1")).unwrap();
        store.put_image(img("app:latest")).unwrap();
        store.remove_image("app:1").unwrap();
        assert!(store.has_blob(&cfg, cfg_sz) && store.has_blob(&man, man_sz) && store.has_blob(&idx, idx_sz), "second tag still holds all blobs");
        store.remove_image("app:latest").unwrap();
        assert!(!store.has_blob(&cfg, cfg_sz) && !store.has_blob(&man, man_sz) && !store.has_blob(&idx, idx_sz), "last tag frees raw manifest and index blobs");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_push_leaves_the_registry_manifest_in_repo_digests() {
        let root = std::env::temp_dir().join(format!("asagiri-store-push-test-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let d = |c: &str| format!("sha256:{}", c.repeat(64));
        let image = |name: &str, config: &str, index: Option<String>| Image { mirror: None,
            name: name.into(),
            digest: d(config),
            index_digest: index,
            local_tag: true,
            config_digest: d(config),
            layers: Vec::new(),
            size: 0,
            platform: "linux/arm64".into(),
            created: String::new(),
            pulled_at: 0,
            config: RunConfig::default(),
        };
        // Built here: no registry has it yet, so no RepoDigest, as with Docker.
        store.put_image(image("localhost:5000/built:1", "1", None)).unwrap();
        // The same image's other tags: one in its repository, one in another registry.
        store.put_image(image("localhost:5000/built:latest", "1", None)).unwrap();
        store.put_image(image("localhost:5001/built:1", "1", None)).unwrap();
        // Pulled: alpine's index. Tagged in its repository it keeps that; in
        // another it has none there, rather than a digest that one lacks.
        let pulled = Image { digest: d("8"), local_tag: false, ..image("alpine:latest", "2", Some(d("9"))) };
        assert_eq!(pulled.tagged("alpine:old".into()).repo_digest(), Some(format!("alpine@{}", d("9"))));
        store.put_image(pulled.tagged("localhost:5000/tagged:1".into())).unwrap();
        store.put_image(image("localhost:5000/other:1", "3", None)).unwrap();
        let repo_digest = |n: &str| store.find(n).unwrap().unwrap().repo_digest();
        for n in ["localhost:5000/built:1", "localhost:5000/tagged:1", "localhost:5000/other:1"] {
            assert_eq!(repo_digest(n), None, "{n}");
        }
        store.set_pushed("localhost:5000/built:1", &d("1"), &d("a")).unwrap();
        store.set_pushed("localhost:5000/tagged:1", &d("2"), &d("b")).unwrap();
        // The name now another image: that one keeps its own.
        store.set_pushed("localhost:5000/other:1", &d("4"), &d("c")).unwrap();
        assert_eq!(repo_digest("localhost:5000/built:1"), Some(format!("localhost:5000/built@{}", d("a"))));
        // Pushing one tag gives the repository's other tags of it the digest; elsewhere it has none.
        assert_eq!(repo_digest("localhost:5000/built:latest"), Some(format!("localhost:5000/built@{}", d("a"))));
        assert!(!store.find("localhost:5000/built:1").unwrap().unwrap().local_tag);
        assert!(store.find("localhost:5000/built:latest").unwrap().unwrap().local_tag);
        assert_eq!(repo_digest("localhost:5001/built:1"), None);
        assert_eq!(repo_digest("localhost:5000/tagged:1"), Some(format!("localhost:5000/tagged@{}", d("b"))));
        assert_eq!(repo_digest("localhost:5000/other:1"), None);
        // And a pull by the pushed digest finds the image here.
        assert!(store.find(&format!("localhost:5000/built@{}", d("a"))).unwrap().is_some());
        fs::remove_dir_all(&root).unwrap();
    }

    fn scratch(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("asagiri-store-{tag}-test-{}", std::process::id()))
    }

    fn named(name: &str) -> Image {
        Image { mirror: None,
            name: name.into(),
            digest: format!("sha256:{}", "1".repeat(64)),
            index_digest: None,
            local_tag: false,
            config_digest: format!("sha256:{}", "2".repeat(64)),
            layers: Vec::new(),
            size: 0,
            platform: "linux/arm64".into(),
            created: String::new(),
            pulled_at: 0,
            config: RunConfig::default(),
        }
    }

    fn names(store: &Store) -> Vec<String> {
        let mut n: Vec<String> = store
            .images()
            .unwrap()
            .into_iter()
            .map(|i| i.name)
            .collect();
        n.sort();
        n
    }

    fn corrupt_files(root: &Path) -> Vec<PathBuf> {
        fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("images.json.corrupt.")
            })
            .collect()
    }

    #[test]
    fn a_shorter_rewrite_over_a_longer_index_is_recovered() {
        let root = scratch("interleaved");
        let _ = fs::remove_dir_all(&root);
        let store = Store::open(&root).unwrap();
        let all: Vec<String> = (0..8).map(|i| format!("app{i}:latest")).collect();
        for n in &all {
            store.put_image(named(n)).unwrap();
        }
        // What two interleaved writers left: a shorter document written over
        // the longer one in place, without truncating, so the old tail is still there.
        let path = root.join("images.json");
        let long = fs::read(&path).unwrap();
        let shorter = serde_json::to_vec_pretty(&store.images().unwrap()[..7]).unwrap();
        let mut torn = long.clone();
        torn[..shorter.len()].copy_from_slice(&shorter);
        assert!(torn.len() > shorter.len() && serde_json::from_slice::<Vec<Image>>(&torn).is_err());
        fs::write(&path, &torn).unwrap();

        // The index reads again, with what its first document held, and the damaged file is kept.
        assert_eq!(names(&store), all[..7]);
        let aside = corrupt_files(&root);
        assert_eq!(aside.len(), 1);
        assert_eq!(fs::read(&aside[0]).unwrap(), torn);
        assert!(serde_json::from_slice::<Vec<Image>>(&fs::read(&path).unwrap()).is_ok());
        // And it takes new images as before.
        store.put_image(named("after:1")).unwrap();
        assert_eq!(names(&store).len(), 8);
        assert_eq!(corrupt_files(&root).len(), 1);
        fs::remove_dir_all(&root).unwrap();
    }

    // Upstream salvages the complete records of a truncated index. Asagiri
    // recovers only a complete leading array, so it leaves this one unchanged.
    #[test]
    fn a_truncated_index_is_left_unchanged() {
        let root = scratch("truncated");
        let _ = fs::remove_dir_all(&root);
        let store = Store::open(&root).unwrap();
        for n in ["a:1", "b:1", "c:1"] {
            store.put_image(named(n)).unwrap();
        }
        let path = root.join("images.json");
        let bytes = fs::read(&path).unwrap();
        assert_eq!(store.index_damage().unwrap(), None, "no copy, no damage");
        let truncated = &bytes[..bytes.len() - 40];
        fs::write(&path, truncated).unwrap();
        assert_eq!(store.images().unwrap_err().kind(), io::ErrorKind::InvalidData);
        // An index that cannot be read cannot rule out lost images.
        assert_eq!(store.index_damage().unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read(&path).unwrap(), truncated);
        assert!(corrupt_files(&root).is_empty());
        fs::remove_dir_all(&root).unwrap();
    }

    /// The image a repaired index dropped is named while its backup is
    /// kept, the first time the index is read too, and is no longer missing
    /// once it is back in the list (upstream's truncated-index assertions,
    /// on Asagiri's repair of a complete array with a stale tail).
    #[test]
    fn index_damage_names_what_a_repaired_index_dropped() {
        let root = scratch("damage");
        let _ = fs::remove_dir_all(&root);
        let store = Store::open(&root).unwrap();
        assert_eq!(store.index_damage().unwrap(), None, "no copy, no damage");
        let mut torn = serde_json::to_vec(&vec![named("a:1"), named("b:1")]).unwrap();
        torn.extend_from_slice(br#",{"name":"c:1","digest":"#);
        fs::write(root.join("images.json"), &torn).unwrap();
        let damage = store.index_damage().unwrap().unwrap();
        assert_eq!(names(&store), ["a:1", "b:1"]);
        assert_eq!(corrupt_files(&root).len(), 1);
        assert_eq!((damage.copies, damage.missing), (corrupt_files(&root), vec!["c:1".to_owned()]));
        store.put_image(named("c:1")).unwrap();
        assert!(store.index_damage().unwrap().unwrap().missing.is_empty());
        for c in corrupt_files(&root) {
            fs::remove_file(c).unwrap();
        }
        assert_eq!(store.index_damage().unwrap(), None, "removing the copy ends it");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn record_names_are_the_records_own() {
        let bytes = serde_json::to_vec_pretty(&vec![named("a:1"), named("b:1"), named("c:1")]).unwrap();
        assert_eq!(record_names(&bytes), ["a:1", "b:1", "c:1"]);
        // A field inside a record that is called name too is not a record.
        assert_eq!(record_names(br#"[{"name": "a:1", "config": {"name": "no"}, "x": [1, {"y": 2}]}, {"name":"b:1"}]"#), ["a:1", "b:1"]);
        let compact = serde_json::to_vec(&vec![named("a:1"), named("b:1")]).unwrap();
        assert_eq!(record_names(&compact), ["a:1", "b:1"]);
        // Cut inside the last record, after its name: still named.
        let at = bytes.windows(9).rposition(|w| w == b"\"digest\":").unwrap();
        assert_eq!(missing(&bytes[..at], &[named("a:1")]), ["b:1", "c:1"]);
        // Cut inside the name itself: no half name.
        let at = bytes.windows(5).rposition(|w| w == b"c:1\",").unwrap() + 1;
        assert_eq!(record_names(&bytes[..at]), ["a:1", "b:1"]);
    }

    // Upstream starts an unreadable index over. Asagiri keeps failing
    // requests and leaves the original bytes in place.
    #[test]
    fn an_unreadable_index_is_left_unchanged() {
        let root = scratch("garbage");
        let _ = fs::remove_dir_all(&root);
        let store = Store::open(&root).unwrap();
        let path = root.join("images.json");
        fs::write(&path, b"not json at all").unwrap();
        assert_eq!(store.images().unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert!(store.find("alpine:3.20").is_err());
        assert!(store.put_image(named("alpine:3.20")).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"not json at all");
        assert!(corrupt_files(&root).is_empty());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn concurrent_writes_all_land_and_leave_no_trailing_bytes() {
        let root = scratch("concurrent-removals");
        let _ = fs::remove_dir_all(&root);
        Store::open(&root).unwrap();
        // Each writer has its own Store, as the daemon and the CLI do.
        let writers: Vec<_> = (0..16)
            .map(|t| {
                let root = root.clone();
                std::thread::spawn(move || {
                    let store = Store::open(&root).unwrap();
                    for i in 0..10_u32 {
                        store.put_image(named(&format!("t{t}/img:{i}"))).unwrap();
                        if i % 3 == 0 {
                            store
                                .remove_image(&format!("t{t}/img:{}", i.saturating_sub(1)))
                                .unwrap();
                        }
                    }
                })
            })
            .collect();
        for w in writers {
            w.join().unwrap();
        }
        let bytes = fs::read(root.join("images.json")).unwrap();
        let images: Vec<Image> = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(bytes, serde_json::to_vec_pretty(&images).unwrap());
        // Per writer: 10 added; at i = 0, 3, 6, 9 one is removed (img:0, 2, 5, 8).
        assert_eq!(images.len(), 16 * (10 - 4));
        assert!(corrupt_files(&root).is_empty());
        let stray: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        assert!(stray.is_empty(), "{stray:?}");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn repo_strips_a_tag_but_not_a_port() {
        let named = |name: &str| Image { mirror: None,
            name: name.into(),
            digest: String::new(),
            index_digest: None,
            local_tag: false,
            config_digest: String::new(),
            layers: Vec::new(),
            size: 0,
            platform: String::new(),
            created: String::new(),
            pulled_at: 0,
            config: RunConfig::default(),
        };
        assert_eq!(named("alpine:latest").repo(), "alpine");
        assert_eq!(named("localhost:5000/app:1").repo(), "localhost:5000/app");
        assert_eq!(named("localhost:5000/app").repo(), "localhost:5000/app");
        assert_eq!(named(&format!("kindest/node@sha256:{}", "a".repeat(64))).repo(), "kindest/node");
    }

    #[test]
    fn labels_survive_a_save_and_a_load() {
        let root =
            std::env::temp_dir().join(format!("asagiri-store-labels-test-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let image = Image { mirror: None,
            name: "labelled:1".into(),
            digest: format!("sha256:{}", "1".repeat(64)),
            index_digest: None,
            local_tag: false,
            config_digest: format!("sha256:{}", "2".repeat(64)),
            layers: Vec::new(),
            size: 0,
            platform: "linux/arm64".into(),
            created: String::new(),
            pulled_at: 0,
            config: RunConfig {
                labels: Some([("com.example.label".to_owned(), "1".to_owned())]
                    .into_iter()
                    .collect()),
                ..Default::default()
            },
        };
        store.put_image(image).unwrap();
        let labels = store.find("labelled:1").unwrap().unwrap().config.labels.unwrap();
        assert_eq!(
            labels.get("com.example.label").map(String::as_str),
            Some("1")
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn old_indexes_read_labels_from_the_config_without_rewriting_the_index() {
        let root = std::env::temp_dir().join(format!("asagiri-old-labels-{}-{}", std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
        let store = Store::open(&root).unwrap();
        let stored = serde_json::json!({"config": {"Labels": {"vendor.feature": "enabled", "empty": ""}}});
        let mut blob = store.ingest().unwrap();
        blob.write_all(&serde_json::to_vec(&stored).unwrap()).unwrap();
        let (digest, _) = blob.finish().unwrap();
        let mut image = crate::archive::from_config("legacy:latest".into(), &digest, &stored, Vec::new());
        image.config.labels = None;
        store.put_image(image.clone()).unwrap();
        let before = fs::read(root.join("images.json")).unwrap();
        let reopened = Store::open(&root).unwrap();
        let image = reopened.find("legacy:latest").unwrap().unwrap();
        assert!(image.config.labels.is_none());
        assert_eq!(reopened.image_labels(&image).unwrap(), stored["config"]["Labels"]);
        assert_eq!(fs::read(root.join("images.json")).unwrap(), before);
        // A known empty map never consults a missing blob or invents labels.
        let mut known = image;
        known.config.labels = Some(Default::default());
        fs::remove_file(reopened.blob_path(&digest).unwrap()).unwrap();
        assert!(reopened.image_labels(&known).unwrap().is_null());
        // Cached nonempty labels also remain usable without rereading a blob.
        known.config.labels = Some([("vendor.feature".into(), "cached".into())].into_iter().collect());
        assert_eq!(reopened.image_labels(&known).unwrap(), serde_json::json!({"vendor.feature": "cached"}));
        known.config.labels = None;
        assert!(reopened.image_labels(&known).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
