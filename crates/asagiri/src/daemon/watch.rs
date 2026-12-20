//! Changes made on the Mac to bind-mounted files, sent into the VM as
//! inotify events.
//!
//! The VM sees the Mac's files over virtiofs, and Apple's virtiofs server
//! tells the guest nothing when a file changes on the Mac: a file watcher in
//! a container (Vite, webpack, nodemon, `cargo watch`) never heard of a save
//! made in an editor on the Mac. Reads were always fresh; only the event was
//! missing.
//!
//! This watches the bind sources of running containers with FSEvents and
//! sends each change to the guest agent as `OP\tPATH` (`Msg::FsEvents`),
//! which raises the inotify event Linux would for a change made in the VM
//! (crates/asagiri-init/src/linux/fsnotify.rs, and the guest kernel's
//! /proc/asagiri-fsnotify). Nothing is written to the files.
//!
//! A change a container makes itself reaches the Mac too, and comes back as
//! a second event: watchers see it twice, which they take as one change.

use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use super::engine::Engine;

/// Where the Mac's filesystem is mounted in the VM.
const MAC_ROOT: &str = "/mnt/mac";
/// How often the set of bind sources is looked at again.
const RESCAN: Duration = Duration::from_secs(1);
/// Keep watching a bind source across back-to-back `docker run --rm -v` gaps
/// longer than virtiofs's 1 s dentry cache timeout (#399).
const KEEP_RECENT: Duration = Duration::from_secs(3);
/// FSEvents' latency: changes within it arrive together.
const LATENCY: f64 = 0.05;
/// At most this many lines per message to the guest.
const BATCH: usize = 512;
/// The callback never waits for the guest or grows an unbounded queue.
const QUEUED_BATCHES: usize = 16;
/// How often to renew the guest's FSEvents-backed bind-mount cache lease
/// (guest kernel lease lasts 15 s; renewing every 5 s leaves wide headroom).
const LEASE_RENEW: Duration = Duration::from_secs(5);
/// Guest kernel FSEvents cache lease duration (`ASAGIRI_FSEVENTS_LEASE_SECS`).
const LEASE_TTL: Duration = Duration::from_secs(15);
const LEASE_LINE: &str = "L\t/mnt/mac";
const EXPIRE_LINE: &str = "E\t/mnt/mac";

/// Set `ASAGIRI_NO_BIND_CACHE=1` to keep Apple's 1 s virtiofs TTL and per-open
/// GETATTR even while FSEvents watches are active.
fn bind_cache_enabled() -> bool {
    std::env::var_os("ASAGIRI_NO_BIND_CACHE").is_none_or(|v| v.is_empty() || v == "0")
}

static WAKE: OnceLock<Mutex<Option<SyncSender<Vec<(String, u32)>>>>> = OnceLock::new();
/// Active host paths currently covered by a live FSEvents stream, so container
/// start can synchronously expire `/mnt/mac` before spawning a process whose
/// bind source is not yet watched (#1441).
static ACTIVE_ROOTS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
/// Incremented whenever `prepare_start` revokes the guest lease. Checked under
/// `LEASE_LOCK` before `asagiri-watch` sends `L\t/mnt/mac` so a stale watcher
/// snapshot cannot re-arm the lease right after `prepare_start` revokes it.
static START_EXPIRE_SEQ: AtomicU64 = AtomicU64::new(0);
/// Serializes guest lease control (`E\t/mnt/mac` vs `L\t/mnt/mac`) between
/// `prepare_start` and `asagiri-watch`.
static LEASE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn lease_lock() -> &'static Mutex<()> {
    LEASE_LOCK.get_or_init(|| Mutex::new(()))
}

fn set_active_roots(paths: Vec<String>) {
    if let Ok(mut guard) = ACTIVE_ROOTS.get_or_init(|| Mutex::new(Vec::new())).lock() {
        *guard = paths;
    }
}

fn is_under_root(path: &str, root: &str) -> bool {
    let p = path.trim_end_matches('/');
    let r = root.trim_end_matches('/');
    if r.is_empty() {
        return p.starts_with('/');
    }
    p == r || p.strip_prefix(r).is_some_and(|rest| rest.starts_with('/'))
}

fn needs_start_expire(mounts: &[String], watched_container: bool, active: &[String]) -> bool {
    let mut has_mac = false;
    for m in mounts {
        let Some(src) = m.split('\t').next().and_then(crate::guest::mac_host_path) else {
            continue;
        };
        has_mac = true;
        if !watched_container || !active.iter().any(|r| is_under_root(&src, r)) {
            return true;
        }
    }
    let _ = has_mac;
    false
}

/// Synchronously revokes `/mnt/mac`'s 15 s cache lease before a container's
/// process starts whenever any of its Mac bind mounts is not currently covered
/// by an active FSEvents watch (including unwatched containers like `asagiri-k8s`
/// or a newly added/re-mounted bind root), then wakes `asagiri-watch` (#1441).
pub fn prepare_start(vm: &super::vmlink::VmLink, mounts: &[String], watched_container: bool) {
    let _lease = lease_lock().lock().unwrap_or_else(|e| e.into_inner());
    let active = ACTIVE_ROOTS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    if needs_start_expire(mounts, watched_container, &active) {
        START_EXPIRE_SEQ.fetch_add(1, Ordering::Release);
        let _ = vm.fs_events(&[EXPIRE_LINE.to_owned()]);
        drop(_lease);
        notify();
    }
}

/// Wakes `asagiri-watch` immediately when a container with Mac bind mounts starts,
/// so short-lived `docker run --rm -v` containers begin watching right away.
pub fn notify() {
    if let Some(lock) = WAKE.get()
        && let Ok(guard) = lock.lock()
        && let Some(tx) = guard.as_ref()
    {
        // A full queue already wakes the thread; never block a start.
        let _ = tx.try_send(Vec::new());
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum VolumeLocality {
    Local,
    Missing,
    RemoteOrError,
}

/// Probes whether `path` sits on a local macOS filesystem (`MNT_LOCAL`),
/// distinguishing a deleted path (`ENOENT`/`ENOTDIR`) from a network volume
/// (SMB, NFS, WebDAV) or statfs failure.
fn probe_local_volume(path: &str) -> VolumeLocality {
    let Ok(cpath) = std::ffi::CString::new(path) else { return VolumeLocality::RemoteOrError };
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    // SAFETY: `cpath` is NUL-terminated and `st` is valid writable storage.
    if unsafe { libc::statfs(cpath.as_ptr(), &mut st) } != 0 {
        return match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::ENOENT | libc::ENOTDIR) => VolumeLocality::Missing,
            _ => VolumeLocality::RemoteOrError,
        };
    }
    if (st.f_flags & libc::MNT_LOCAL as u32) != 0 {
        VolumeLocality::Local
    } else {
        VolumeLocality::RemoteOrError
    }
}

/// Returns true when `path` sits on a local macOS filesystem (`MNT_LOCAL`),
/// where FSEvents observes all changes. Network volumes (SMB, NFS, WebDAV) can
/// change from other hosts without FSEvents notifications and must stay on
/// Apple's 1 s TTL instead of the 15 s lease.
#[cfg(test)]
fn is_local_volume(path: &str) -> bool {
    probe_local_volume(path) == VolumeLocality::Local
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LeaseAction {
    /// Leave the guest lease untouched.
    None,
    /// Renew the 15 s guest lease without bumping `fc->epoch`.
    Renew,
    /// Bump `fc->epoch` and clear the lease, then grant a fresh 15 s lease.
    ExpireAndRenew,
    /// Bump `fc->epoch` and clear the lease.
    ExpireOnly,
}

fn roots_covered_by(new_roots: &[Root], old_roots: &[Root]) -> bool {
    !new_roots.is_empty()
        && new_roots
            .iter()
            .all(|r| old_roots.iter().any(|o| o.local && is_under_root(&r.path, &o.path)))
}

fn decide_lease_action(
    lease_ok: bool,
    had_live_lease: bool,
    had_any_lease: bool,
    renew_due: bool,
    roots_changed: bool,
    continuous_coverage: bool,
) -> LeaseAction {
    if lease_ok {
        if !had_live_lease || (roots_changed && !continuous_coverage) {
            LeaseAction::ExpireAndRenew
        } else if renew_due {
            LeaseAction::Renew
        } else {
            LeaseAction::None
        }
    } else if had_any_lease || roots_changed {
        LeaseAction::ExpireOnly
    } else {
        LeaseAction::None
    }
}

fn format_guest_batch(first: Vec<(String, u32)>, rx: &Receiver<Vec<(String, u32)>>, roots: &[Root], known: &mut Known, lease_ok: bool) -> (Vec<String>, bool) {
    let (mut lines, lost) = lines_with_lost(first, rx, roots, known);
    if lost && lease_ok {
        lines.insert(0, EXPIRE_LINE.to_owned());
        lines.push(LEASE_LINE.to_owned());
    } else if lost {
        lines.insert(0, EXPIRE_LINE.to_owned());
    }
    (lines, lost)
}

pub fn start(engine: Weak<Engine>) {
    let _ = std::thread::Builder::new().name("asagiri-watch".into()).spawn(move || run(engine));
}

/// The bind sources to watch, with the event id each is owed changes from:
/// those of running containers, plus those seen within KEEP_RECENT.
fn active_sources(
    now: std::collections::BTreeMap<String, u64>,
    recent: &mut HashMap<String, (Instant, u64)>,
    at: Instant,
) -> std::collections::BTreeMap<String, u64> {
    recent.retain(|_, (seen, _)| at.saturating_duration_since(*seen) < KEEP_RECENT);
    for (p, start) in &now {
        recent.insert(p.clone(), (at, *start));
    }
    let mut all = now;
    for (p, (_, start)) in recent.iter() {
        all.entry(p.clone()).or_insert(*start);
    }
    all
}

/// Reconciles retiring roots against `ACTIVE_ROOTS` before tearing down the
/// stream: shrinks `ACTIVE_ROOTS` to the kept subset, re-reads live sources so
/// a concurrent container start on a retiring root either appears in `now` or
/// sees itself uncovered in `prepare_start`, and restores `ACTIVE_ROOTS` if the
/// retiring root became live again.
fn reconcile_retiring_roots(
    roots: &[Root],
    has_stream: bool,
    recent: &mut HashMap<String, (Instant, u64)>,
    at: Instant,
    mut now: std::collections::BTreeMap<String, u64>,
    mut reread_live: impl FnMut() -> std::collections::BTreeMap<String, u64>,
) -> std::collections::BTreeMap<String, u64> {
    if has_stream && roots.iter().any(|r| !now.contains_key(&r.path)) {
        let kept: Vec<String> = roots
            .iter()
            .filter(|r| now.contains_key(&r.path))
            .map(|r| r.path.clone())
            .collect();
        set_active_roots(kept);
        now = active_sources(reread_live(), recent, at);
        if roots.iter().map(|r| &r.path).eq(now.keys()) {
            set_active_roots(roots.iter().map(|r| r.path.clone()).collect());
        }
    }
    now
}

/// Sends a lease control action while serialized with `prepare_start` under
/// `LEASE_LOCK`. Returns `false` if `prepare_start` incremented
/// `START_EXPIRE_SEQ` after `seen_start_expire`, signaling the caller to drop
/// `lease_sent_at` and re-scan before arming a lease.
fn send_lease_action_serialized(
    action: LeaseAction,
    seen_start_expire: u64,
    mut send: impl FnMut(&[String]) -> std::io::Result<()>,
) -> Option<bool> {
    let _lease = lease_lock().lock().unwrap_or_else(|e| e.into_inner());
    if START_EXPIRE_SEQ.load(Ordering::Acquire) != seen_start_expire {
        return None;
    }
    match action {
        LeaseAction::ExpireAndRenew => {
            let batch = [EXPIRE_LINE.to_owned(), LEASE_LINE.to_owned()];
            Some(send(&batch).is_ok())
        }
        LeaseAction::Renew => {
            let batch = [LEASE_LINE.to_owned()];
            Some(send(&batch).is_ok())
        }
        LeaseAction::ExpireOnly => {
            let batch = [EXPIRE_LINE.to_owned()];
            let _ = send(&batch);
            Some(false)
        }
        LeaseAction::None => Some(false),
    }
}

fn run(engine: Weak<Engine>) {
    let (tx, rx) = sync_channel::<Vec<(String, u32)>>(QUEUED_BATCHES);
    if let Ok(mut slot) = WAKE.get_or_init(|| Mutex::new(None)).lock() {
        *slot = Some(tx.clone());
    }
    let mut stream: Option<Stream> = None;
    let mut roots: Vec<Root> = Vec::new();
    let mut recent: HashMap<String, (Instant, u64)> = HashMap::new();
    let mut known = Known::new();
    let mut resume = 0;
    let mut rescan = false;
    let mut lease_sent_at: Option<Instant> = None;
    let mut seen_start_expire = START_EXPIRE_SEQ.load(Ordering::Acquire);
    loop {
        let Some(e) = engine.upgrade() else { return };
        let start_seq = START_EXPIRE_SEQ.load(Ordering::Acquire);
        if start_seq != seen_start_expire {
            lease_sent_at = None;
            seen_start_expire = start_seq;
        }
        let now_at = Instant::now();
        let now = active_sources(e.mac_bind_sources(), &mut recent, now_at);
        let now = reconcile_retiring_roots(&roots, stream.is_some(), &mut recent, now_at, now, || e.mac_bind_sources());
        let cache_on = bind_cache_enabled();
        let unwatched = e.has_unwatched_mac_binds();
        let paths_changed = !roots.iter().map(|r| &r.path).eq(now.keys());
        // A retry of a stream that failed to start is not a change of roots.
        let roots_changed = paths_changed;
        let mut continuous_coverage = false;
        if paths_changed || (stream.is_none() && !now.is_empty()) {
            // The new stream picks up where the old one stopped, so changes
            // made in between are not lost; Known is kept with it. It starts
            // before the old one stops, so it resumes from the last id the
            // old one has delivered so far (a repeat is reported once: Known
            // compares the files themselves).
            let old_stream = stream.take();
            let had_stream = old_stream.is_some();
            if let Some(old) = &old_stream {
                resume = old.1.load(Ordering::Relaxed);
            }
            let cur = current_event_id();
            let old_roots = std::mem::take(&mut roots);
            (roots, resume) = replay_roots(now, &old_roots, resume);
            if roots.is_empty() {
                rescan = false;
                known = Known::new();
            }
            let since = since_for(resume);
            known.sync(&roots);
            // Start the replacement stream before flushing and stopping the
            // old one so kept roots have overlapped live coverage with no
            // blind gap during stream swap.
            if !roots.is_empty() {
                let dirs = watch_dirs(&roots.iter().map(|r| r.path.clone()).collect::<Vec<_>>());
                stream = Stream::start(&dirs, roots.clone(), tx.clone(), since, cur).inspect_err(|err| crate::diag::warn!("could not watch bind mounts for changes", error = err)).ok();
            }
            if let Some(old) = old_stream {
                if stream.is_some() {
                    old.flush_sync();
                }
                let lost = old.2.clone();
                drop(old); // Finish callbacks before reading their lost flag.
                rescan |= lost.swap(false, Ordering::Relaxed);
            }
            set_active_roots(if stream.is_some() { roots.iter().map(|r| r.path.clone()).collect() } else { Vec::new() });
            continuous_coverage = had_stream && since != SINCE_NOW && stream.is_some() && roots_covered_by(&roots, &old_roots);
        }
        for r in &mut roots {
            r.refresh_local();
        }
        let all_local = !roots.is_empty() && roots.iter().all(|r| r.local);
        let lease_ok = stream.is_some() && all_local && !unwatched && cache_on;
        if let Some(vm) = e.awake_link() {
            let had_any_lease = lease_sent_at.is_some();
            let had_live_lease = lease_sent_at.is_some_and(|t| t.elapsed() < LEASE_TTL);
            let renew_due = lease_sent_at.is_none_or(|t| t.elapsed() >= LEASE_RENEW);
            let action = decide_lease_action(lease_ok, had_live_lease, had_any_lease, renew_due, roots_changed, continuous_coverage);
            match send_lease_action_serialized(action, seen_start_expire, |batch| vm.fs_events(batch)) {
                None => {
                    lease_sent_at = None;
                    continue;
                }
                Some(true) => {
                    lease_sent_at = Some(Instant::now());
                }
                Some(false) => {
                    if matches!(action, LeaseAction::ExpireOnly) {
                        lease_sent_at = None;
                    }
                }
            }
        } else {
            lease_sent_at = None;
        }
        drop(e);
        let mut first = match rx.recv_timeout(RESCAN) {
            Ok(events) => events,
            Err(RecvTimeoutError::Timeout) => Vec::new(),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        rescan |= stream.as_ref().is_some_and(|s| s.2.swap(false, Ordering::Relaxed));
        if rescan {
            first.push(("/".to_owned(), flag::LOST));
            rescan = false;
        }
        let (mut lines, lost) = format_guest_batch(first, &rx, &roots, &mut known, lease_ok);
        if lines.is_empty() || stream.is_none() {
            continue;
        }
        let Some(e) = engine.upgrade() else { return };
        if let Some(vm) = e.awake_link() {
            if lost && lease_ok {
                let _lease = lease_lock().lock().unwrap_or_else(|e| e.into_inner());
                let rearm = START_EXPIRE_SEQ.load(Ordering::Acquire) == seen_start_expire;
                if !rearm && lines.last().is_some_and(|l| l == LEASE_LINE) {
                    lines.pop();
                }
                for chunk in lines.chunks(BATCH) {
                    let _ = vm.fs_events(chunk);
                }
                if rearm {
                    lease_sent_at = Some(Instant::now());
                } else {
                    lease_sent_at = None;
                }
            } else {
                for chunk in lines.chunks(BATCH) {
                    let _ = vm.fs_events(chunk);
                }
            }
        }
    }
}

/// Resume existing roots after their consumed events, and include changes to
/// new roots from container start through discovery by the watch thread.
fn replay_roots(now: std::collections::BTreeMap<String, u64>, previous: &[Root], resume: u64) -> (Vec<Root>, u64) {
    let roots: Vec<_> = now.into_iter().map(|(path, start)| {
        if let Some(old) = previous.iter().find(|r| r.path == path) {
            let mut root = old.clone();
            root.start_id = root.start_id.max(resume);
            root
        } else {
            Root::new(path, start)
        }
    }).collect();
    let since = roots.iter().map(|root| root.start_id).min().unwrap_or(0);
    (roots, since)
}

/// The folders to give FSEvents: a bind-mounted folder itself, a bind-mounted
/// file's folder (FSEvents watches folders).
fn watch_dirs(roots: &[String]) -> Vec<String> {
    let mut dirs: Vec<String> = roots
        .iter()
        .map(|r| if std::path::Path::new(r).is_dir() { r.clone() } else { std::path::Path::new(r).parent().map_or_else(|| "/".to_owned(), |p| p.display().to_string()) })
        .collect();
    dirs.sort();
    dirs.dedup();
    dirs
}

/// This batch and whatever else is already waiting, as guest lines: each
/// path looked at once, however many times it changed. Also reports whether
/// FSEvents signalled lost events in this batch so the caller can bump the
/// guest dentry epoch.
fn lines_with_lost(first: Vec<(String, u32)>, rx: &Receiver<Vec<(String, u32)>>, roots: &[Root], known: &mut Known) -> (Vec<String>, bool) {
    let mut order = Vec::new();
    let mut flags: HashMap<String, u32> = HashMap::new();
    let mut rescan = false;
    // Leave a continually busy producer for the next turn so bind changes
    // and shutdown remain observable during a filesystem storm.
    for (path, f) in first.into_iter().chain(rx.try_iter().take(QUEUED_BATCHES).flatten()) {
        // FSEvents lost changes under `path`: look at the files themselves.
        if f & flag::LOST != 0 {
            rescan = true;
        }
        let Some(path) = under(&path, roots) else { continue };
        match flags.get_mut(&path) {
            Some(old) => *old |= f,
            None => {
                flags.insert(path.clone(), f);
                order.push(path);
            }
        }
    }
    if rescan {
        // One bounded scan for the whole batch, even when thousands of
        // lost-change notices name overlapping directories.
        for path in known.rescan("/", roots) {
            // Named by a rescan, not by FSEvents: nothing is known to have
            // happened to it.
            if !flags.contains_key(&path) {
                flags.insert(path.clone(), flag::LOST);
                order.push(path);
            }
        }
    }
    let mut out = Vec::new();
    for path in order {
        let guest = crate::guest::mac_guest_path(&path);
        for op in known.check(&path, flags[&path]) {
            out.push(format!("{op}\t{guest}"));
        }
    }
    (out, rescan)
}

/// Where a new stream starts: after the last event the old one delivered,
/// or now if it delivered none.
fn since_for(last: u64) -> u64 {
    if last == 0 { SINCE_NOW } else { last }
}

/// A bind source being watched.
#[derive(Clone, Debug)]
struct Root {
    path: String,
    /// Its volume tells apart names that differ only by case. Looked at once
    /// here, not per event.
    sensitive: bool,
    /// Events at or below this id happened before the source was added.
    start_id: u64,
    /// True once `statfs` has confirmed a local (`MNT_LOCAL`) volume. Preserved
    /// across `ENOENT`/`ENOTDIR` so deleting an unrelated bind directory during
    /// its `KEEP_RECENT` window does not revoke the global lease.
    local: bool,
}

impl Root {
    fn new(path: String, start_id: u64) -> Root {
        let sensitive = case_sensitive(&path);
        let local = probe_local_volume(&path) == VolumeLocality::Local;
        Root { path, sensitive, start_id, local }
    }

    fn apply_locality(&mut self, probe: VolumeLocality) {
        match probe {
            VolumeLocality::Local => self.local = true,
            VolumeLocality::Missing => {}
            VolumeLocality::RemoteOrError => self.local = false,
        }
    }

    fn refresh_local(&mut self) {
        self.apply_locality(probe_local_volume(&self.path));
    }
}

/// Whether the volume of `path` is case-sensitive. Assume it is when that
/// can't be told, to avoid matching another source.
fn case_sensitive(path: &str) -> bool {
    let Ok(c) = std::ffi::CString::new(path) else { return true };
    // SAFETY: a NUL-terminated path.
    unsafe { libc::pathconf(c.as_ptr(), libc::_PC_CASE_SENSITIVE) != 0 }
}

/// The newest event id FSEvents has issued so far.
pub(super) fn current_event_id() -> u64 {
    // SAFETY: takes no arguments.
    unsafe { FSEventsGetCurrentEventId() }
}

/// `path` spelled as `root` if it is or is inside it, else None.
fn spell(path: &str, root: &str, sensitive: bool) -> Option<String> {
    if !valid_path(path) || !valid_path(root) {
        return None;
    }
    let root = trimmed(root);
    if root == "/" {
        return Some(path.to_owned());
    }
    let head = path.get(..root.len())?;
    let rest = &path[root.len()..];
    let same = if sensitive { head == root } else { head.eq_ignore_ascii_case(root) };
    (same && (rest.is_empty() || rest.starts_with('/'))).then(|| format!("{root}{rest}"))
}

/// The bind source `path` is or is inside, and `path` spelled as that source
/// is written. Mac folders ignore case unless their volume says otherwise,
/// and FSEvents may spell a path as it is on disk rather than as the bind
/// source was written.
fn root_of<'a>(path: &str, roots: &'a [Root]) -> Option<(&'a Root, String)> {
    roots.iter().find_map(|r| {
        let spelling = spell(path, &r.path, r.sensitive)?;
        let root = trimmed(&r.path);
        let head = path.get(..root.len())?;
        // A case-insensitive bind volume does not imply all its ancestors
        // are case-insensitive. Verify the actual source identity too.
        (head == root || same_file(head, root) || deleted_alias(head, root, r.sensitive))
            .then_some((r, spelling))
    })
}

fn under(path: &str, roots: &[Root]) -> Option<String> {
    root_of(path, roots).map(|(_, s)| s)
}

fn valid_path(path: &str) -> bool {
    path.starts_with('/') && !path.contains(['\n', '\0'])
        && !path.split('/').any(|part| part == "..")
        && MAC_ROOT.len() + path.len() < 4096
}

fn same_file(a: &str, b: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

fn deleted_alias(a: &str, b: &str, sensitive: bool) -> bool {
    if sensitive || ![a, b].iter().all(|p| std::fs::symlink_metadata(p).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)) {
        return false;
    }
    let (Some(a), Some(b)) = (std::path::Path::new(a).parent(), std::path::Path::new(b).parent()) else { return false };
    a.to_str().zip(b.to_str()).is_some_and(|(a, b)| same_file(a, b) && !case_sensitive(b))
}

/// Whether an event is to be ignored: the end of a history replay, or a
/// change under a source from before the source was added. Root-changed and
/// mount events carry no id and always count; a path under no source (a
/// lost-changes event for a folder above one) is left to the caller. Under
/// nested sources the oldest decides: a parent added later must not hide a
/// change the already-watched child is owed.
fn stale(path: &str, id: u64, flags: u32, roots: &[Root]) -> bool {
    if flags & flag::HISTORY_DONE != 0 {
        return true;
    }
    if flags & (flag::ROOT_CHANGED | flag::MOUNT | flag::UNMOUNT) != 0 {
        return false;
    }
    roots
        .iter()
        .filter(|r| spell(path, &r.path, r.sensitive).is_some())
        .map(|r| r.start_id)
        .min()
        .is_some_and(|start| id <= start)
}

/// `dir` without trailing slashes ("/" stays).
fn trimmed(dir: &str) -> &str {
    let t = dir.trim_end_matches('/');
    if t.is_empty() { "/" } else { t }
}

/// What a path was when last looked at: enough to tell what changed.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Meta {
    dir: bool,
    dev: u64,
    ino: u64,
    size: u64,
    mtime: (i64, i64),
    ctime: (i64, i64),
    mode: u32,
    owner: (u32, u32),
}

impl Meta {
    /// The path's Meta, and whether it was made since `since`.
    fn of(path: &str, since: std::time::SystemTime) -> Option<(Meta, bool)> {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::symlink_metadata(path).ok()?;
        let new = m.created().is_ok_and(|t| t >= since);
        Some((Meta { dir: m.is_dir(), dev: m.dev(), ino: m.ino(), size: m.size(), mtime: (m.mtime(), m.mtime_nsec()), ctime: (m.ctime(), m.ctime_nsec()), mode: m.mode(), owner: (m.uid(), m.gid()) }, new))
    }
}

/// What changed, from what the path was and is. FSEvents' flags only say
/// which paths to look at: they keep a path's earlier changes (a chmod
/// after a write still says "modified"), and can be lost in a storm.
/// `new`: the path was made since watching began, so unknown means created.
/// `flags`: FSEvents' flags for the path, used only for a path not known
/// before, where there is nothing to compare with: a created or renamed
/// path that is there is created, a removed or renamed one that is gone is
/// deleted. A rescan (`flags` says changes were lost, with no item flag)
/// only records a path it hasn't seen.
fn ops(was: Option<Meta>, now: Option<Meta>, new: bool, flags: u32) -> Vec<char> {
    let quiet = flags & flag::LOST != 0 && flags & flag::ITEM == 0;
    match (was, now) {
        (None, None) => if flags & (flag::REMOVED | flag::RENAMED) != 0 { vec!['D'] } else { Vec::new() },
        (Some(_), None) => vec!['D'],
        // A file made with content: created, then written, as in the VM.
        (None, Some(n)) if new => if n.dir { vec!['C'] } else { vec!['C', 'M'] },
        // Here before watching began and not seen since: the flags say what
        // happened (a folder gets nothing but its creation: children say more).
        (None, Some(n)) if flags & (flag::CREATED | flag::RENAMED) != 0 => if n.dir { vec!['C'] } else { vec!['C', 'M'] },
        (None, Some(_)) if quiet => Vec::new(),
        (None, Some(n)) => if n.dir { Vec::new() } else { vec!['M'] },
        // Folders: a child's change moves a folder's times, which Linux
        // doesn't report on the folder; only its own mode or owner count,
        // and another folder taking its name (rm -rf and mkdir, or mv onto
        // it), which the guest must look up again.
        (Some(w), Some(n)) if n.dir => {
            if !w.dir || (w.dev, w.ino) != (n.dev, n.ino) {
                vec!['D', 'C']
            } else if (w.mode, w.owner) != (n.mode, n.owner) {
                vec!['A']
            } else {
                Vec::new()
            }
        }
        (Some(w), Some(n)) => {
            if w.dir {
                vec!['D', 'C', 'M']
            } else if (w.dev, w.ino) != (n.dev, n.ino) || w.size != n.size || w.mtime != n.mtime {
                // Written, or replaced by a rename onto it (how editors save).
                vec!['M']
            } else if w.ctime != n.ctime || (w.mode, w.owner) != (n.mode, n.owner) {
                vec!['A']
            } else {
                Vec::new()
            }
        }
    }
}

/// Every path looked at since watching began, as it was then.
struct Known {
    paths: HashMap<String, Meta>,
    /// Used for a path under no source in `starts`.
    since: std::time::SystemTime,
    /// When each source began to be watched: a file made before that isn't new.
    starts: Vec<(String, std::time::SystemTime)>,
}

/// Paths remembered at most; past it, cached knowledge is dropped (a
/// path then counts as "here before watching began").
const MAX_KNOWN: usize = 200_000;
/// Paths a rescan looks at at most.
const MAX_RESCAN: usize = 100_000;

impl Known {
    fn new() -> Known {
        // A second back: a file made just before the stream started is new.
        Known { paths: HashMap::new(), since: std::time::SystemTime::now() - Duration::from_secs(1), starts: Vec::new() }
    }

    /// Follows the set of sources: a source new here starts being watched
    /// now, one gone has its paths forgotten.
    fn sync(&mut self, roots: &[Root]) {
        self.starts.retain(|(p, _)| roots.iter().any(|r| r.path == *p));
        for r in roots {
            if !self.starts.iter().any(|(p, _)| *p == r.path) {
                // A second back: a file made just before it was added is new.
                self.starts.push((r.path.clone(), std::time::SystemTime::now() - Duration::from_secs(1)));
            }
        }
        self.paths.retain(|p, _| under(p, roots).is_some());
    }

    /// The time before which a file under the source of `path` isn't new.
    fn since_of(&self, path: &str) -> std::time::SystemTime {
        // `path` is spelled as its source, so an exact match is right.
        self.starts.iter().filter(|(r, _)| spell(path, r, true).is_some()).map(|(_, t)| *t).min().unwrap_or(self.since)
    }

    /// What changed at `path` since it was last looked at, remembering now.
    fn check(&mut self, path: &str, flags: u32) -> Vec<char> {
        let now = Meta::of(path, self.since_of(path));
        let was = match now {
            Some((m, _)) => {
                if self.paths.len() >= MAX_KNOWN && !self.paths.contains_key(path) {
                    self.paths.clear();
                }
                self.paths.insert(path.to_owned(), m)
            }
            None => self.paths.remove(path),
        };
        ops(was, now.map(|n| n.0), now.is_some_and(|n| n.1), flags)
    }

    /// The paths to look at after FSEvents lost changes under `dir`: what's
    /// there now and what was known there, inside the bind sources only.
    fn rescan(&self, dir: &str, roots: &[Root]) -> Vec<String> {
        self.rescan_limit(dir, roots, MAX_RESCAN)
    }

    fn rescan_limit(&self, dir: &str, roots: &[Root], limit: usize) -> Vec<String> {
        let dir = trimmed(dir);
        if limit == 0 || !valid_path(dir) {
            return Vec::new();
        }
        // Every source `dir` is, or is above ("/" is above all of them) ...
        let mut tops: Vec<String> = roots.iter().filter(|r| valid_path(&r.path) && (dir == "/" || spell(&r.path, dir, r.sensitive).is_some())).take(limit).map(|r| trimmed(&r.path).to_owned()).collect();
        // ... and `dir` itself when it is inside one.
        if let Some(d) = under(dir, roots) {
            tops.push(d);
        }
        tops.sort();
        tops.dedup();
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        // Remember vanished paths too, so a lost deletion can be reported.
        for p in self.paths.keys().filter(|p| tops.iter().any(|t| spell(p, t, true).is_some())).take(limit) {
            seen.insert(p.clone());
            out.push(p.clone());
        }
        let mut stack = tops;
        let mut visited = HashSet::new();
        let mut examined = 0;
        while let Some(p) = stack.pop() {
            if out.len() >= limit || examined >= limit {
                break;
            }
            if !visited.insert(p.clone()) {
                continue;
            }
            examined += 1;
            if seen.insert(p.clone()) {
                out.push(p.clone());
            }
            // Do not walk symlinks, including a symlink used as a top.
            if !std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) {
                continue;
            }
            if let Ok(entries) = std::fs::read_dir(&p) {
                for entry in entries {
                    // Check inside the directory too: one directory can
                    // contain more entries than the entire scan budget.
                    if out.len() >= limit || examined >= limit {
                        break;
                    }
                    examined += 1;
                    let Ok(entry) = entry else { continue };
                    let name = entry.file_name();
                    let Some(name) = name.to_str() else { continue };
                    let child = format!("{}/{name}", p.trim_end_matches('/'));
                    let Some(child) = under(&child, roots) else { continue };
                    if entry.file_type().is_ok_and(|t| t.is_dir()) {
                        stack.push(child.clone());
                    }
                    if seen.insert(child.clone()) {
                        out.push(child);
                    }
                }
            }
        }
        out
    }
}

mod flag {
    pub const MUST_SCAN_SUB_DIRS: u32 = 0x1;
    pub const USER_DROPPED: u32 = 0x2;
    pub const KERNEL_DROPPED: u32 = 0x4;
    /// Changes under the path were lost.
    pub const LOST: u32 = MUST_SCAN_SUB_DIRS | USER_DROPPED | KERNEL_DROPPED;
    pub const CREATED: u32 = 0x100;
    pub const REMOVED: u32 = 0x200;
    pub const RENAMED: u32 = 0x800;
    pub const HISTORY_DONE: u32 = 0x10;
    pub const ROOT_CHANGED: u32 = 0x20;
    pub const MOUNT: u32 = 0x40;
    pub const UNMOUNT: u32 = 0x80;
    /// Every flag that says what happened to an item.
    pub const ITEM: u32 = 0xff00;
}

// FSEvents (CoreServices), CoreFoundation and libdispatch, as much as this uses.
type FSEventStreamRef = *mut c_void;
type CFRef = *const c_void;

#[repr(C)]
struct FSEventStreamContext {
    version: isize,
    info: *mut c_void,
    retain: *const c_void,
    release: *const c_void,
    copy_description: *const c_void,
}

type Callback = extern "C" fn(FSEventStreamRef, *mut c_void, usize, *mut c_void, *const u32, *const u64);

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn FSEventStreamCreate(alloc: CFRef, cb: Callback, ctx: *const FSEventStreamContext, paths: CFRef, since: u64, latency: f64, flags: u32) -> FSEventStreamRef;
    fn FSEventStreamSetDispatchQueue(stream: FSEventStreamRef, queue: *mut c_void);
    fn FSEventStreamStart(stream: FSEventStreamRef) -> u8;
    fn FSEventStreamFlushSync(stream: FSEventStreamRef);
    fn FSEventStreamStop(stream: FSEventStreamRef);
    fn FSEventStreamInvalidate(stream: FSEventStreamRef);
    fn FSEventStreamRelease(stream: FSEventStreamRef);
    fn FSEventsGetCurrentEventId() -> u64;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeArrayCallBacks: u8;
    fn CFStringCreateWithBytes(alloc: CFRef, bytes: *const u8, len: isize, encoding: u32, external: u8) -> CFRef;
    fn CFArrayCreate(alloc: CFRef, values: *const CFRef, count: isize, callbacks: *const u8) -> CFRef;
    fn CFRelease(cf: CFRef);
}

unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attr: *const c_void) -> *mut c_void;
    fn dispatch_sync_f(queue: *mut c_void, ctx: *mut c_void, work: extern "C" fn(*mut c_void));
}

const UTF8: u32 = 0x0800_0100;
const SINCE_NOW: u64 = u64::MAX;
const CREATE_NO_DEFER: u32 = 0x2;
const CREATE_FILE_EVENTS: u32 = 0x10;

/// What the callback has: where to send changes, and the bind sources, so
/// only their changes are copied out of FSEvents (a bind-mounted file is
/// watched through its whole folder, often the home folder).
struct Info {
    tx: SyncSender<Vec<(String, u32)>>,
    roots: Vec<Root>,
    warned: AtomicBool,
    /// The highest event id delivered so far.
    last: Arc<AtomicU64>,
    /// A dropped callback batch is recovered by a bounded source rescan.
    lost: Arc<AtomicBool>,
}

/// A running FSEvents stream; dropping it stops it.
struct Stream(FSEventStreamRef, Arc<AtomicU64>, Arc<AtomicBool>);

impl Stream {
    /// The last event id the stream delivered, 0 if none.
    #[cfg(test)]
    fn last_id(&self) -> u64 {
        self.1.load(Ordering::Relaxed)
    }
}

// SAFETY: the stream is only started and torn down from the thread that
// owns this, and FSEvents' calls are thread-safe.
unsafe impl Send for Stream {}

extern "C" fn on_events(_: FSEventStreamRef, info: *mut c_void, n: usize, paths: *mut c_void, flags: *const u32, ids: *const u64) {
    if n == 0 {
        return;
    }
    // SAFETY: FSEvents passes `n` C strings and `n` flags, and `info` is the
    // Info this stream was made with, freed only by `release_info` once the
    // stream is gone.
    let (info, paths, flags) = unsafe { (&*(info as *const Info), std::slice::from_raw_parts(paths as *const *const c_char, n), std::slice::from_raw_parts(flags, n)) };
    // SAFETY: as above, `n` ids.
    let ids = unsafe { std::slice::from_raw_parts(ids, n) };
    if let Some(&max) = ids.iter().max() {
        info.last.fetch_max(max, Ordering::Relaxed);
    }
    let mut events = Vec::with_capacity(BATCH);
    for ((p, &f), &id) in paths.iter().zip(flags).zip(ids) {
        let lost = f & flag::LOST != 0;
        if lost {
            info.lost.store(true, Ordering::Relaxed);
        }
        if lost && !info.warned.swap(true, Ordering::Relaxed) {
            crate::diag::info!("FSEvents dropped changes to bind mounts; looking at the files again");
        }
        // SAFETY: a NUL-terminated path from FSEvents.
        let Ok(path) = unsafe { CStr::from_ptr(*p) }.to_str() else { continue };
        if stale(path, id, f, &info.roots) {
            continue;
        }
        // A lost-changes event may name a folder above a bind source.
        if valid_path(path) && (lost || under(path, &info.roots).is_some()) {
            events.push((path.to_owned(), f));
            if events.len() == BATCH && !deliver(info, std::mem::take(&mut events)) {
                return;
            }
        }
    }
    if !events.is_empty() {
        deliver(info, events);
    }
}

fn deliver(info: &Info, events: Vec<(String, u32)>) -> bool {
    match info.tx.try_send(events) {
        Ok(()) => true,
        Err(TrySendError::Full(_)) => {
            info.lost.store(true, Ordering::Relaxed);
            if !info.warned.swap(true, Ordering::Relaxed) {
                crate::diag::warn!("bind-mount file events exceeded the pending limit; rescanning watched sources");
            }
            false
        }
        Err(TrySendError::Disconnected(_)) => false,
    }
}

/// The context's release: FSEvents calls it once the stream is released and
/// no callback can run again.
extern "C" fn release_info(info: *const c_void) {
    // SAFETY: the Box made in Stream::start, released once.
    drop(unsafe { Box::from_raw(info as *mut Info) });
}

fn queue() -> *mut c_void {
    static QUEUE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    // SAFETY: a serial queue made once and kept for the process's life.
    *QUEUE.get_or_init(|| unsafe { dispatch_queue_create(c"dev.asagiri.watch".as_ptr(), std::ptr::null()) } as usize) as *mut c_void
}

impl Stream {
    fn flush_sync(&self) {
        // Must only be called from `asagiri-watch`, never from `queue()`.
        // SAFETY: `self.0` is a started FSEvents stream owned by this thread.
        unsafe { FSEventStreamFlushSync(self.0) };
    }

    fn start(dirs: &[String], roots: Vec<Root>, tx: SyncSender<Vec<(String, u32)>>, since: u64, cur: u64) -> std::io::Result<Stream> {
        // Until an event comes, a restart resumes from where this one began.
        let last = Arc::new(AtomicU64::new(if since == SINCE_NOW { cur } else { since }));
        let lost = Arc::new(AtomicBool::new(false));
        let info = Box::into_raw(Box::new(Info { tx, roots, warned: AtomicBool::new(false), last: last.clone(), lost: lost.clone() }));
        // SAFETY: CoreFoundation objects made and released here. FSEvents
        // owns `info` from FSEventStreamCreate on and frees it through
        // `release_info`; before that it is still ours.
        unsafe {
            let strings: Vec<CFRef> = dirs.iter().map(|d| CFStringCreateWithBytes(std::ptr::null(), d.as_ptr(), d.len() as isize, UTF8, 0)).filter(|s| !s.is_null()).collect();
            let array = CFArrayCreate(std::ptr::null(), strings.as_ptr(), strings.len() as isize, &raw const kCFTypeArrayCallBacks);
            for s in &strings {
                CFRelease(*s);
            }
            let ctx = FSEventStreamContext { version: 0, info: info.cast(), retain: std::ptr::null(), release: release_info as *const c_void, copy_description: std::ptr::null() };
            let stream = FSEventStreamCreate(std::ptr::null(), on_events, &ctx, array, since, LATENCY, CREATE_FILE_EVENTS | CREATE_NO_DEFER);
            CFRelease(array);
            if stream.is_null() {
                drop(Box::from_raw(info));
                return Err(std::io::Error::other("FSEventStreamCreate failed"));
            }
            FSEventStreamSetDispatchQueue(stream, queue());
            if FSEventStreamStart(stream) == 0 {
                FSEventStreamInvalidate(stream);
                FSEventStreamRelease(stream);
                return Err(std::io::Error::other("FSEventStreamStart failed"));
            }
            Ok(Stream(stream, last, lost))
        }
    }
}

extern "C" fn tear_down(stream: *mut c_void) {
    // SAFETY: a started stream, torn down once.
    unsafe {
        FSEventStreamStop(stream);
        FSEventStreamInvalidate(stream);
        FSEventStreamRelease(stream);
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // On the stream's own serial queue, so no callback is running while
        // it stops. Never called from that queue (only from asagiri-watch).
        // SAFETY: the queue lives for the process; the stream is ours.
        unsafe { dispatch_sync_f(queue(), self.0, tear_down) };
    }
}

#[cfg(test)]
mod tests {
    use super::{Known, Meta, Root, flag, ops, since_for, stale, trimmed, under, SINCE_NOW};

    fn root(path: &str, sensitive: bool, start_id: u64) -> Root {
        Root { path: path.to_owned(), sensitive, start_id, local: true }
    }

    #[test]
    fn newly_discovered_bind_replays_its_first_edit_without_replaying_other_roots() {
        let previous = [root("/existing", true, 10)];
        let now = [("/existing".to_owned(), 10), ("/new".to_owned(), 30)].into();
        let (roots, since) = super::replay_roots(now, &previous, 50);
        assert_eq!(since, 30);
        assert!(stale("/new/file", 30, 0, &roots));
        assert!(!stale("/new/file", 31, 0, &roots));
        assert!(stale("/existing/file", 49, 0, &roots));
        assert!(!stale("/existing/file", 51, 0, &roots));
    }

    fn file(size: u64, mtime: i64, ctime: i64, mode: u32) -> Option<Meta> {
        Some(Meta { dir: false, dev: 1, ino: 1, size, mtime: (mtime, 0), ctime: (ctime, 0), mode, owner: (501, 20) })
    }

    #[test]
    fn what_each_change_means() {
        // Made since watching began: created and written; a folder created.
        assert_eq!(ops(None, file(1, 1, 1, 0o644), true, 0), ['C', 'M']);
        assert_eq!(ops(None, Some(Meta { dir: true, ..file(0, 1, 1, 0o755).unwrap() }), true, 0), ['C']);
        // Written, or replaced by a rename (a new inode).
        assert_eq!(ops(file(1, 1, 1, 0o644), file(2, 2, 2, 0o644), false, 0), ['M']);
        assert_eq!(ops(file(1, 1, 1, 0o644), Some(Meta { ino: 2, ..file(1, 1, 1, 0o644).unwrap() }), false, 0), ['M']);
        // chmod after a write: only the attributes, whatever FSEvents' flags say.
        assert_eq!(ops(file(2, 2, 2, 0o644), file(2, 2, 3, 0o600), false, 0), ['A']);
        // Nothing changed (a stale event): nothing.
        assert!(ops(file(1, 1, 1, 0o644), file(1, 1, 1, 0o644), false, 0).is_empty());
        // Gone.
        assert_eq!(ops(file(1, 1, 1, 0o644), None, false, 0), ['D']);
        assert!(ops(None, None, false, 0).is_empty());
        // A folder's times move with its children: not reported.
        let d = Meta { dir: true, ..file(0, 1, 1, 0o755).unwrap() };
        assert!(ops(Some(d), Some(Meta { mtime: (9, 0), ctime: (9, 0), ..d }), false, 0).is_empty());
        // Another folder under its name: the old one deleted, a new one created.
        assert_eq!(ops(Some(d), Some(Meta { ino: 2, ..d }), false, 0), ['D', 'C']);
        // Here before watching began, first seen now.
        assert_eq!(ops(None, file(1, 1, 1, 0o644), false, 0), ['M']);
    }

    #[test]
    fn known_paths() {
        let dir = std::env::temp_dir().join(format!("asagiri-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("f").display().to_string();
        let mut k = Known::new();
        std::fs::write(&f, "a").unwrap();
        assert_eq!(k.check(&f, 0), ['C', 'M']);
        assert!(k.check(&f, 0).is_empty());
        std::fs::write(&f, "bb").unwrap();
        assert_eq!(k.check(&f, 0), ['M']);
        std::fs::remove_file(&f).unwrap();
        assert_eq!(k.check(&f, 0), ['D']);
        // A lost-changes rescan finds a file FSEvents never named.
        std::fs::write(&f, "c").unwrap();
        let roots = [root(&dir.display().to_string(), false, 0)];
        assert!(k.rescan(&roots[0].path, &roots).contains(&f));
        // From "/", or a path with a trailing slash, too.
        assert!(k.rescan("/", &roots).contains(&f));
        assert!(k.rescan(&format!("{}/", roots[0].path), &roots).contains(&f));
        assert!(k.rescan(&format!("{}//", roots[0].path), &roots).contains(&f));
        assert_eq!(trimmed("///"), "/");
        assert_eq!(trimmed("/a/b//"), "/a/b");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unknown_paths_by_flags() {
        let was_here = file(1, 1, 1, 0o644);
        let d = Some(Meta { dir: true, ..file(0, 1, 1, 0o755).unwrap() });
        // Gone and never looked at: removed or renamed says deleted.
        assert_eq!(ops(None, None, false, flag::REMOVED), ['D']);
        assert_eq!(ops(None, None, false, flag::RENAMED), ['D']);
        assert!(ops(None, None, false, flag::CREATED).is_empty());
        assert!(ops(None, None, false, 0).is_empty());
        // There and never looked at: created or renamed (the new name of a
        // rename, whose birth is old) is created; a plain write is modified.
        assert_eq!(ops(None, was_here, false, flag::RENAMED), ['C', 'M']);
        assert_eq!(ops(None, was_here, false, flag::CREATED), ['C', 'M']);
        assert_eq!(ops(None, d, false, flag::RENAMED), ['C']);
        assert_eq!(ops(None, was_here, false, 0x1000), ['M']);
    }

    #[test]
    fn deleting_and_renaming_what_was_never_looked_at() {
        let dir = std::env::temp_dir().join(format!("asagiri-watch-del-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let (a, b, c) = (dir.join("a").display().to_string(), dir.join("b").display().to_string(), dir.join("sub/c").display().to_string());
        std::fs::write(&a, "x").unwrap();
        std::fs::write(&c, "x").unwrap();
        let mut k = Known::new();
        k.since += std::time::Duration::from_secs(3600); // everything here predates watching
        std::fs::rename(&a, &b).unwrap();
        assert_eq!(k.check(&a, flag::RENAMED), ['D']);
        assert_eq!(k.check(&b, flag::RENAMED), ['C', 'M']);
        // rm -rf: the file and then the folder, both reported removed.
        std::fs::remove_dir_all(dir.join("sub")).unwrap();
        assert_eq!(k.check(&c, flag::REMOVED), ['D']);
        assert_eq!(k.check(&dir.join("sub").display().to_string(), flag::REMOVED), ['D']);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_folder_replaced_by_another_is_deleted_and_created() {
        let dir = std::env::temp_dir().join(format!("asagiri-watch-dir-{}", std::process::id()));
        let (a, b) = (dir.join("a"), dir.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let p = a.display().to_string();
        let mut k = Known::new();
        assert_eq!(k.check(&p, flag::CREATED), ['C']);
        // Its mode alone: attributes.
        std::fs::set_permissions(&a, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        assert_eq!(k.check(&p, 0), ['A']);
        // `mv b a` onto the empty folder: same name and kind, another folder.
        std::fs::rename(&b, &a).unwrap();
        assert_eq!(k.check(&p, flag::RENAMED), ['D', 'C']);
        assert!(k.check(&p, 0).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_replaced_by_safe_write_rename_is_reported_even_at_same_size() {
        let dir = std::env::temp_dir().join(format!("asagiri-watch-safewrite-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("app.ts");
        let tmp = dir.join(".app.ts.tmp");
        let p = target.display().to_string();

        std::fs::write(&target, "same").unwrap();
        let mut k = Known::new();
        assert_eq!(k.check(&p, flag::CREATED), ['C', 'M']);
        assert!(k.check(&p, 0).is_empty());

        // Safe-write rename with identical byte length: new inode must still emit 'M'.
        std::fs::write(&tmp, "diff").unwrap();
        std::fs::rename(&tmp, &target).unwrap();
        assert_eq!(k.check(&p, flag::RENAMED), ['M']);
        assert!(k.check(&p, 0).is_empty());

        // Pre-existing file never seen by Known before its first safe-write rename.
        let pre = dir.join("pre.ts");
        let pre_p = pre.display().to_string();
        std::fs::write(&pre, "v0").unwrap();
        let mut k2 = Known::new();
        k2.since += std::time::Duration::from_secs(3600);
        std::fs::write(&tmp, "v1").unwrap();
        std::fs::rename(&tmp, &pre).unwrap();
        assert_eq!(k2.check(&pre_p, flag::RENAMED), ['C', 'M']);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn prefix_confusion_and_poison_paths_outside_roots_are_ignored() {
        let roots = [root("/Users/a/app", false, 0), root("/opt/work", false, 0)];
        // Exact prefix collision must never match.
        assert_eq!(under("/Users/a/app2/file.ts", &roots), None);
        assert_eq!(under("/opt/work2/file.ts", &roots), None);
        assert_eq!(under("/opt/work_evil/file.ts", &roots), None);
        // Paths outside roots are ignored.
        assert_eq!(under("/etc/passwd", &roots), None);
        assert_eq!(under("", &roots), None);
        // Unicode, spaces, and dot-prefixed temp files inside a root stay scoped.
        assert_eq!(under("/Users/a/app/.app.ts.tmp", &roots).as_deref(), Some("/Users/a/app/.app.ts.tmp"));
        assert_eq!(under("/Users/a/app/dir with space/café.ts", &roots).as_deref(), Some("/Users/a/app/dir with space/café.ts"));
        assert_eq!(under("/opt/work/..hidden", &roots).as_deref(), Some("/opt/work/..hidden"));
    }

    #[test]
    fn a_rescan_stays_silent_about_files_it_never_saw() {
        let dir = std::env::temp_dir().join(format!("asagiri-watch-rescan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (old, young) = (dir.join("old").display().to_string(), dir.join("young").display().to_string());
        std::fs::write(&old, "x").unwrap();
        let mut k = Known::new();
        k.since += std::time::Duration::from_secs(3600);
        assert!(k.check(&old, flag::LOST).is_empty());
        // Remembered now, so a real change is seen.
        std::fs::write(&old, "yy").unwrap();
        assert_eq!(k.check(&old, 0), ['M']);
        // Born since watching began: created even in a rescan.
        k.since -= std::time::Duration::from_secs(7200);
        std::fs::write(&young, "x").unwrap();
        assert_eq!(k.check(&young, flag::LOST), ['C', 'M']);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_stream_starts_where_the_old_one_stopped() {
        assert_eq!(since_for(0), SINCE_NOW);
        assert_eq!(since_for(12345), 12345);
    }

    #[test]
    fn only_inside_bind_sources() {
        let roots = [root("/Users/a/app", false, 0), root("/Users/a/.env", false, 0)];
        assert_eq!(under("/Users/a/app/src/main.js", &roots).as_deref(), Some("/Users/a/app/src/main.js"));
        assert_eq!(under("/Users/a/.env", &roots).as_deref(), Some("/Users/a/.env"));
        assert_eq!(under("/users/A/App/src/main.js", &roots), None, "a case variant must resolve to the same source");
        assert_eq!(under("/Users/a/application/x", &roots), None);
        assert_eq!(under("/Users/a/.envrc", &roots), None);
        assert_eq!(under("/Users/a/app/../secret", &roots), None);
        assert_eq!(under("/Users/a/app/bad\nM\t/mnt/mac/outside", &roots), None);
        assert_eq!(under("/Users/a/app/bad\0suffix", &roots), None);
        assert_eq!(under("/Users/a/app/x", &[root("/", true, 0)]).as_deref(), Some("/Users/a/app/x"));
        assert_eq!(under("/Users/a/app/x", &[root("/Users/a/app/", true, 0)]).as_deref(), Some("/Users/a/app/x"));
    }

    #[test]
    fn case_is_kept_on_case_sensitive_volumes() {
        let roots = [root("/Volumes/cs/app", true, 0)];
        assert_eq!(under("/Volumes/cs/app/x", &roots).as_deref(), Some("/Volumes/cs/app/x"));
        assert_eq!(under("/Volumes/cs/App/x", &roots), None);
        assert_eq!(under("/volumes/cs/app", &roots), None);
        let roots = [root("/Volumes/cs/app", false, 0)];
        assert_eq!(under("/Volumes/cs/App/x", &roots), None, "volume policy alone must not match another source");
    }

    #[test]
    fn events_from_before_a_source_was_added_are_dropped() {
        let roots = [root("/a", false, 0), root("/b", false, 100)];
        // The old source loses nothing; the new one nothing at or before 100.
        assert!(!stale("/a/x", 5, flag::CREATED, &roots));
        assert!(stale("/b/x", 100, flag::CREATED, &roots));
        assert!(stale("/b", 50, flag::CREATED, &roots));
        assert!(!stale("/b/x", 101, flag::CREATED, &roots));
        // History done, whatever its path or id.
        assert!(stale("/a/x", 500, flag::HISTORY_DONE, &roots));
        // Root changed and mounts have no id and always count.
        assert!(!stale("/b", 0, flag::ROOT_CHANGED, &roots));
        assert!(!stale("/b", 0, flag::MOUNT, &roots));
        assert!(!stale("/b", 0, flag::UNMOUNT, &roots));
        // A folder above a source (changes lost) is not under one.
        assert!(!stale("/", 1, flag::MUST_SCAN_SUB_DIRS, &roots));
    }

    #[test]
    fn a_new_parent_source_does_not_hide_its_watched_childs_changes() {
        // /u/app was watched from id 5; a container then binds /u (from 100).
        let roots = [root("/u", false, 100), root("/u/app", false, 5)];
        assert!(!stale("/u/app/x", 50, flag::CREATED, &roots));
        assert!(stale("/u/other", 50, flag::CREATED, &roots));
        assert!(stale("/u/app/x", 5, flag::CREATED, &roots));
    }

    #[test]
    fn a_new_source_counts_only_files_made_after_it_was_added() {
        let dir = std::env::temp_dir().join(format!("asagiri-watch-new-{}", std::process::id()));
        let (old_root, new_root) = (dir.join("old"), dir.join("new"));
        std::fs::create_dir_all(&old_root).unwrap();
        std::fs::create_dir_all(&new_root).unwrap();
        let (fo, fnw) = (old_root.join("f").display().to_string(), new_root.join("f").display().to_string());
        std::fs::write(&fo, "x").unwrap();
        std::fs::write(&fnw, "x").unwrap();
        let mut k = Known::new();
        k.sync(&[root(&old_root.display().to_string(), false, 0)]);
        // The second source is added an hour from now, by the clock of its start.
        k.sync(&[root(&old_root.display().to_string(), false, 0), root(&new_root.display().to_string(), false, 9)]);
        for (_, t) in k.starts.iter_mut().filter(|(p, _)| p.ends_with("new")) {
            *t += std::time::Duration::from_secs(3600);
        }
        // Both files were made a moment ago: new in the first source, not in the second.
        assert!(k.since_of(&fo) < k.since_of(&fnw));
        assert_eq!(k.check(&fo, 0), ['C', 'M']);
        assert_eq!(k.check(&fnw, 0), ['M']);
        // Dropping a source forgets its paths and start.
        k.sync(&[root(&old_root.display().to_string(), false, 0)]);
        assert!(!k.paths.contains_key(&fnw) && k.paths.contains_key(&fo));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    struct Temp(std::path::PathBuf);

    impl Temp {
        fn new() -> Temp {
            let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let path = std::env::temp_dir().join(format!("asagiri-filewatch-{}-{nonce}", std::process::id()));
            std::fs::create_dir(&path).unwrap();
            Temp(path.canonicalize().unwrap())
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn case_variants_only_match_the_same_real_source() {
        let temp = Temp::new();
        let root = temp.0.join("MixedCase");
        std::fs::create_dir(&root).unwrap();
        let other = temp.0.join("mixedcase");
        let roots = [Root::new(root.to_str().unwrap().to_owned(), 0)];
        if !other.exists() {
            std::fs::create_dir(&other).unwrap();
        }
        let expected = super::same_file(root.to_str().unwrap(), other.to_str().unwrap());
        assert_eq!(under(other.to_str().unwrap(), &roots).is_some(), expected);
        std::fs::remove_dir(&root).unwrap();
        if expected {
            assert!(under(other.to_str().unwrap(), &roots).is_some(), "deleting a case-insensitive source still reports its deletion");
        }
    }

    #[test]
    fn rescans_are_bounded_deduplicated_and_do_not_walk_symlinks() {
        use std::os::unix::fs::symlink;
        let temp = Temp::new();
        let bind = temp.0.join("bind");
        let outside = temp.0.join("outside");
        std::fs::create_dir_all(bind.join("nested")).unwrap();
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("secret"), b"outside").unwrap();
        symlink(&outside, bind.join("escape")).unwrap();
        for i in 0..40 {
            std::fs::write(bind.join(format!("file-{i}")), b"before").unwrap();
            std::fs::write(bind.join("nested").join(format!("child-{i}")), b"nested").unwrap();
        }
        std::fs::write(bind.join("bad\nname"), b"not representable in the protocol").unwrap();
        let roots = [Root::new(bind.to_str().unwrap().into(), 0), Root::new(bind.join("nested").to_str().unwrap().into(), 0)];
        let mut known = Known::new();
        let deleted = bind.join("file-0").to_str().unwrap().to_owned();
        known.check(&deleted, 0);
        std::fs::remove_file(&deleted).unwrap();
        let limited = known.rescan_limit("/", &roots, 8);
        assert!(limited.len() <= 8, "{limited:?}");
        let all = known.rescan_limit("/", &roots, 1000);
        assert_eq!(all.iter().collect::<super::HashSet<_>>().len(), all.len());
        assert!(all.contains(&deleted), "remembered deletions must survive a rescan");
        assert!(all.iter().all(|p| under(p, &roots).is_some() && !p.ends_with("/secret") && !p.contains('\n')));
        assert!(all.iter().any(|p| p.ends_with("/nested/child-39")));
        assert!(known.rescan_limit(outside.to_str().unwrap(), &roots, 1000).is_empty());
    }

    #[test]
    fn lost_event_rescan_recovers_real_file_changes() {
        use std::os::unix::fs::PermissionsExt;
        let temp = Temp::new();
        let roots = [Root::new(temp.0.to_str().unwrap().into(), 0)];
        let deleted = temp.0.join("deleted");
        let edited = temp.0.join("edited");
        let metadata = temp.0.join("metadata");
        for p in [&deleted, &edited, &metadata] {
            std::fs::write(p, b"old").unwrap();
        }
        std::fs::set_permissions(&metadata, std::fs::Permissions::from_mode(0o640)).unwrap();
        let mut known = Known::new();
        for p in [&deleted, &edited, &metadata] {
            known.check(p.to_str().unwrap(), 0);
        }
        std::fs::remove_file(&deleted).unwrap();
        std::fs::write(&edited, b"new contents").unwrap();
        std::fs::set_permissions(&metadata, std::fs::Permissions::from_mode(0o600)).unwrap();
        let created = temp.0.join("created");
        std::fs::write(&created, b"new file").unwrap();
        let (_tx, rx) = super::sync_channel(super::QUEUED_BATCHES);
        let changes = super::lines_with_lost(vec![("/".into(), flag::LOST)], &rx, &roots, &mut known).0;
        for (op, path) in [('D', &deleted), ('M', &edited), ('A', &metadata), ('C', &created), ('M', &created)] {
            assert!(changes.contains(&format!("{op}\t{}{}", super::MAC_ROOT, path.display())), "{changes:?}");
        }
        let repeated = super::lines_with_lost(vec![("/".into(), flag::LOST)], &rx, &roots, &mut known).0;
        assert!(repeated.is_empty(), "unchanged files must not trigger repeated rebuilds: {repeated:?}");
    }

    #[test]
    fn adding_a_parent_preserves_the_childs_original_start_time() {
        let mut known = Known::new();
        let old = known.since;
        known.starts = vec![
            ("/owned".into(), old + std::time::Duration::from_secs(3600)),
            ("/owned/app".into(), old),
        ];
        assert_eq!(known.since_of("/owned/app/file"), old);
        assert_eq!(known.since_of("/owned/other"), old + std::time::Duration::from_secs(3600));
    }

    #[test]
    fn native_stream_resume_recovers_a_write_between_streams() {
        use super::{FSEventStreamFlushSync, Stream};
        let temp = Temp::new();
        let file = temp.0.join("watched");
        std::fs::write(&file, b"initial").unwrap();
        let cur = super::current_event_id();
        let roots = vec![Root::new(file.to_str().unwrap().into(), cur)];
        let dirs = vec![temp.0.to_str().unwrap().to_owned()];
        let (tx, rx) = super::sync_channel(super::QUEUED_BATCHES);
        let stream = Stream::start(&dirs, roots.clone(), tx.clone(), SINCE_NOW, cur).unwrap();
        let mut known = Known::new();
        known.check(file.to_str().unwrap(), 0);
        // Flush the stream and its callback before simulating reconfiguration.
        // SAFETY: a live stream, called away from its serial callback queue.
        unsafe { FSEventStreamFlushSync(stream.0) };
        while rx.try_recv().is_ok() {}
        let last = stream.last_id();
        assert_ne!(last, 0);
        drop(stream);
        std::fs::write(&file, b"written while no stream existed").unwrap();
        let stream = Stream::start(&dirs, roots.clone(), tx, last, super::current_event_id()).unwrap();
        let expected = format!("M\t{}{}", super::MAC_ROOT, file.display());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            let first = rx.recv_timeout(remaining).expect("the restarted native stream missed the gap edit");
            let changes = super::lines_with_lost(first, &rx, &roots, &mut known).0;
            assert!(changes.iter().all(|s| s.ends_with(file.to_str().unwrap())), "{changes:?}");
            if changes.contains(&expected) {
                break;
            }
        }
        drop(stream);
    }

    #[test]
    fn native_file_bind_receives_writes_atomic_saves_and_deletion() {
        use super::{FSEventStreamFlushSync, Stream, lines_with_lost, sync_channel};
        let temp = Temp::new();
        let file = temp.0.join("watched.txt");
        std::fs::write(&file, b"initial").unwrap();
        let cur = super::current_event_id();
        let roots = vec![Root::new(file.to_str().unwrap().to_owned(), cur)];
        let (tx, rx) = sync_channel(super::QUEUED_BATCHES);
        let stream = Stream::start(&[temp.0.to_str().unwrap().to_owned()], roots.clone(), tx, SINCE_NOW, cur).unwrap();
        let mut known = Known::new();
        for expected in ['M', 'M', 'D'] {
            // SAFETY: a live stream, flushed away from its callback queue.
            unsafe { FSEventStreamFlushSync(stream.0) };
            while rx.try_recv().is_ok() {}
            if expected == 'D' {
                std::fs::remove_file(&file).unwrap();
            } else if std::fs::read(&file).unwrap() == b"initial" {
                std::fs::write(&file, b"edited").unwrap();
            } else {
                let replacement = temp.0.join("save.tmp");
                std::fs::write(&replacement, b"atomic-save").unwrap();
                std::fs::rename(replacement, &file).unwrap();
            }
            std::fs::write(temp.0.join("unrelated.txt"), b"outside the file bind").unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
            loop {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                let first = rx.recv_timeout(remaining).expect("native FSEvents did not report the edit");
                let changes = lines_with_lost(first, &rx, &roots, &mut known).0;
                assert!(changes.iter().all(|line| line.ends_with(file.to_str().unwrap())), "{changes:?}");
                if changes.iter().any(|line| line.starts_with(expected)) {
                    break;
                }
            }
        }
        drop(stream);
    }

    #[test]
    fn callback_batches_are_bounded_and_never_wait_for_a_slow_guest() {
        use super::{Info, Ordering, on_events, sync_channel};
        use std::ffi::CString;
        use std::sync::atomic::AtomicBool;
        let (tx, rx) = sync_channel(2);
        let (done_tx, done_rx) = sync_channel(1);
        let worker = std::thread::spawn(move || {
            // The warning is already emitted; the test never writes user logs.
            let mut info = Info { tx, roots: vec![root("/owned", true, 0)], warned: AtomicBool::new(true), last: super::Arc::new(super::AtomicU64::new(0)), lost: super::Arc::new(AtomicBool::new(false)) };
            let paths: Vec<_> = (0..super::BATCH * 5).map(|i| CString::new(format!("/owned/{i}")).unwrap()).collect();
            let mut pointers: Vec<_> = paths.iter().map(|p| p.as_ptr()).collect();
            let flags = vec![0x1000; paths.len()];
            let ids: Vec<_> = (1..=paths.len() as u64).collect();
            on_events(std::ptr::null_mut(), (&raw mut info).cast(), paths.len(), pointers.as_mut_ptr().cast(), flags.as_ptr(), ids.as_ptr());
            assert!(info.lost.load(Ordering::Relaxed));
            assert_eq!(info.last.load(Ordering::Relaxed), paths.len() as u64);
            assert!(info.warned.load(Ordering::Relaxed));
            done_tx.send(()).unwrap();
        });
        let result = done_rx.recv_timeout(std::time::Duration::from_secs(2));
        if result.is_err() {
            drop(rx); // Release an incorrectly blocking callback before failing.
            worker.join().unwrap();
            panic!("the filesystem callback waited for its consumer");
        }
        let batches: Vec<_> = rx.try_iter().collect();
        assert_eq!(batches.len(), 2);
        assert!(batches.iter().all(|batch| batch.len() == super::BATCH));
        worker.join().unwrap();
    }

    #[test]
    fn keeps_recently_unmounted_sources_across_short_container_gaps() {
        use std::collections::BTreeMap;
        let mut recent = std::collections::HashMap::new();
        let t0 = std::time::Instant::now();
        let started = BTreeMap::from([("/tmp/d".to_owned(), 7)]);
        assert_eq!(super::active_sources(started.clone(), &mut recent, t0), started);
        // Container exited 50 ms later (`docker run --rm -v`): still watched,
        // still owed the changes from its first start.
        assert_eq!(super::active_sources(BTreeMap::new(), &mut recent, t0 + std::time::Duration::from_millis(50)), started);
        // Expired past KEEP_RECENT (3 s): dropped.
        assert!(super::active_sources(BTreeMap::new(), &mut recent, t0 + std::time::Duration::from_secs(4)).is_empty());
    }

    #[test]
    fn lost_events_flag_triggers_epoch_invalidation() {
        let (_tx, rx) = std::sync::mpsc::channel::<Vec<(String, u32)>>();
        let mut known = Known::new();
        let roots = [root("/tmp/no-such-watch-dir", false, 0)];
        let (normal_lines, lost_normal) = super::format_guest_batch(vec![("/tmp/no-such-watch-dir/a".into(), flag::CREATED)], &rx, &roots, &mut known, true);
        assert!(!lost_normal);
        assert!(!normal_lines.iter().any(|l| l == super::EXPIRE_LINE));

        let (dropped_lines, lost_dropped) = super::format_guest_batch(vec![("/tmp/no-such-watch-dir".into(), flag::KERNEL_DROPPED)], &rx, &roots, &mut known, true);
        assert!(lost_dropped);
        assert_eq!(dropped_lines.first().map(String::as_str), Some(super::EXPIRE_LINE));
        assert_eq!(dropped_lines.last().map(String::as_str), Some(super::LEASE_LINE));

        let (dropped_no_lease, lost_no_lease) = super::format_guest_batch(vec![("/tmp/no-such-watch-dir".into(), flag::KERNEL_DROPPED)], &rx, &roots, &mut known, false);
        assert!(lost_no_lease);
        assert_eq!(dropped_no_lease, vec![super::EXPIRE_LINE]);

        assert!(super::is_local_volume("/tmp"));
        assert!(!super::is_local_volume("/no/such/path/for/statfs"));

        // Start-time expiry triggers for unwatched containers (asagiri-k8s) and
        // uncovered bind roots, while already-covered roots skip the extra RPC.
        let active = vec!["/Users/alice/app".to_owned()];
        let covered = vec!["/mnt/mac/Users/alice/app/sub\t/work\trw".to_owned()];
        let uncovered = vec!["/mnt/mac/Users/alice/app2\t/work\trw".to_owned()];
        let nomac = vec!["/var/lib/asagiri/vols/v1\t/data\trw".to_owned()];
        assert!(!super::needs_start_expire(&covered, true, &active));
        assert!(super::needs_start_expire(&uncovered, true, &active));
        assert!(super::needs_start_expire(&covered, false, &active));
        assert!(!super::needs_start_expire(&nomac, false, &active));
    }

    #[test]
    fn retiring_a_root_or_deleting_a_local_dir_keeps_active_lease_without_expire() {
        use super::{LeaseAction, VolumeLocality, decide_lease_action, roots_covered_by};

        let old = [root("/tmp/live", false, 10), root("/tmp/old", false, 20)];
        let after_retire = [root("/tmp/live", false, 10)];
        let with_sub = [root("/tmp/live", false, 10), root("/tmp/live/sub", false, 30)];
        let with_new = [root("/tmp/live", false, 10), root("/tmp/other", false, 30)];
        let with_parent = [root("/tmp", false, 30)];

        assert!(roots_covered_by(&after_retire, &old));
        assert!(roots_covered_by(&with_sub, &old));
        assert!(!roots_covered_by(&with_new, &old));
        assert!(!roots_covered_by(&with_parent, &old));
        assert!(!roots_covered_by(&[], &old));

        // A non-local old root never counts as continuous lease coverage.
        let mut remote_old = old.clone();
        remote_old[0].local = false;
        assert!(!roots_covered_by(&after_retire, &remote_old));

        // Pure retirement with an active lease and continuous stream avoids EXPIRE.
        assert_eq!(decide_lease_action(true, true, true, false, true, true), LeaseAction::None);
        assert_eq!(decide_lease_action(true, true, true, true, true, true), LeaseAction::Renew);
        // Adding an uncovered root, starting without a live lease, or non-continuous stream must EXPIRE.
        assert_eq!(decide_lease_action(true, true, true, false, true, false), LeaseAction::ExpireAndRenew);
        assert_eq!(decide_lease_action(true, false, false, true, true, true), LeaseAction::ExpireAndRenew);
        assert_eq!(decide_lease_action(true, false, true, true, true, true), LeaseAction::ExpireAndRenew);
        // Losing lease eligibility revokes the lease.
        assert_eq!(decide_lease_action(false, true, true, false, false, false), LeaseAction::ExpireOnly);
        assert_eq!(decide_lease_action(false, false, false, false, true, false), LeaseAction::ExpireOnly);
        assert_eq!(decide_lease_action(false, false, false, false, false, false), LeaseAction::None);

        // Deleting a previously confirmed local directory (`ENOENT`) preserves
        // locality through `KEEP_RECENT`, while remote/unknown roots stay non-local.
        let dir = std::env::temp_dir().join(format!("asagiri-watch-local-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut local_root = Root::new(dir.display().to_string(), 1);
        assert!(local_root.local);
        std::fs::remove_dir(&dir).unwrap();
        local_root.refresh_local();
        assert!(local_root.local, "deleting a local root must not flip local to false");
        local_root.apply_locality(VolumeLocality::RemoteOrError);
        assert!(!local_root.local, "remote mount or statfs error must clear local");
        local_root.apply_locality(VolumeLocality::Missing);
        assert!(!local_root.local, "missing path must not promote a non-local root to local");

        let nonexistent = Root::new("/no/such/path/for/statfs".to_owned(), 1);
        assert!(!nonexistent.local);

        // Retiring-root reconciliation shrinks ACTIVE_ROOTS only when a stream
        // is running, and restores it if a concurrent start revives the root.
        let active_now = || {
            super::ACTIVE_ROOTS
                .get_or_init(|| std::sync::Mutex::new(Vec::new()))
                .lock()
                .unwrap()
                .clone()
        };
        let t0 = std::time::Instant::now();
        let live = |paths: &[&str]| paths.iter().map(|p| ((*p).to_owned(), 0u64)).collect::<std::collections::BTreeMap<_, _>>();
        let mut recent = std::collections::HashMap::new();
        super::set_active_roots(Vec::new());
        let out_no_stream = super::reconcile_retiring_roots(&old, false, &mut recent, t0, live(&["/tmp/live"]), || live(&["/tmp/live"]));
        assert_eq!(out_no_stream, live(&["/tmp/live"]));
        assert!(active_now().is_empty(), "must not publish ACTIVE_ROOTS when stream is None");

        super::set_active_roots(vec!["/tmp/live".into(), "/tmp/old".into()]);
        let mut saw_shrunk_during_reread = false;
        let out_revived = super::reconcile_retiring_roots(&old, true, &mut recent, t0, live(&["/tmp/live"]), || {
            saw_shrunk_during_reread = active_now() == vec!["/tmp/live".to_owned()];
            live(&["/tmp/live", "/tmp/old"])
        });
        assert!(saw_shrunk_during_reread, "ACTIVE_ROOTS must drop retiring root before re-reading live mounts");
        assert_eq!(out_revived, live(&["/tmp/live", "/tmp/old"]));
        assert_eq!(active_now(), vec!["/tmp/live".to_owned(), "/tmp/old".to_owned()]);

        let out_retired = super::reconcile_retiring_roots(
            &old,
            true,
            &mut recent,
            t0 + super::KEEP_RECENT + std::time::Duration::from_secs(1),
            live(&["/tmp/live"]),
            || live(&["/tmp/live"]),
        );
        assert_eq!(out_retired, live(&["/tmp/live"]));
        assert_eq!(active_now(), vec!["/tmp/live".to_owned()]);
        super::set_active_roots(Vec::new());

        // Serialized lease send aborts without sending L if prepare_start
        // incremented START_EXPIRE_SEQ since the watcher's snapshot.
        let seq = super::START_EXPIRE_SEQ.load(std::sync::atomic::Ordering::Acquire);
        let mut sent = Vec::new();
        assert_eq!(
            super::send_lease_action_serialized(LeaseAction::Renew, seq, |b| {
                sent.extend_from_slice(b);
                Ok(())
            }),
            Some(true)
        );
        assert_eq!(sent, vec![super::LEASE_LINE]);

        sent.clear();
        super::START_EXPIRE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Release);
        assert_eq!(
            super::send_lease_action_serialized(LeaseAction::Renew, seq, |b| {
                sent.extend_from_slice(b);
                Ok(())
            }),
            None
        );
        assert!(sent.is_empty(), "stale watcher snapshot must not send L after prepare_start");
    }
}
