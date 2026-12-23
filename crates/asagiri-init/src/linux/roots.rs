//! One agent-owned overlay per container, shared by its process and copies.
//! A lease ends only after its child is reaped. Completed copies and stopped
//! processes leave an idle overlay ready for the next copy or start, without
//! an intervening filesystem-wide flush. Removal, reconciliation and shutdown
//! reclaim it asynchronously; its ID stays reserved through worker reap.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use asagiri_proto::StrList;
use super::container::{self, Paths};
use super::removal::Removals;
use super::sys;

// The child module holds one function that Verus proves
// (proofs/init-roots-needs-relabel-of.json).
mod needs_relabel_of;
use needs_relabel_of::needs_relabel_of;

#[derive(Default)]
struct Root {
    users: usize,
    restoring: bool,
    mounted: bool,
    remove: bool,
    discard_when_idle: bool,
    retired: Option<bool>,
    /// Unpacked layer hex digests mounted as lowerdirs for this root, kept
    /// safe from live `RetainLayers` until the mount goes away.
    layers: Vec<String>,
    /// SELinux `context=` mount label active on this overlay mount.
    mount_label: Option<String>,
}

impl Root {
    /// A mounted root must be mounted again for a newly requested SELinux
    /// `mount_label`; an unlabeled user (a copy) shares any mount.
    fn needs_relabel(&self, mount_label: Option<&str>) -> bool {
        needs_relabel_of(self.mounted, self.mount_label.as_deref(), mount_label)
    }
}

#[derive(Default)]
struct State {
    entries: HashMap<String, Root>,
    workers: Removals,
    // Removal may be requested after an unmount worker has already started.
    // Remember what that worker actually did before deciding the next step.
    active: Option<(String, bool)>,
    events: Vec<(String, bool)>,
    preparing_copies: usize,
}

impl State {
    fn finish(&mut self, id: String, removed: bool) {
        if self.entries[&id].remove && !removed {
            self.workers.enqueue(&id);
        } else {
            self.entries.remove(&id);
            self.events.push((id, false));
        }
    }
}

#[derive(Default)]
pub(super) struct Roots(RefCell<State>);

impl Roots {
    pub fn acquire(&self, paths: &Paths, id: &str, layers: StrList<'_>) -> io::Result<PathBuf> {
        self.lease(paths, id, Some(layers), false, false, None)
    }

    /// As [`Roots::acquire`]. When `writable` is true (containers without
    /// `--read-only`), refuses a read-only / `emergency_ro` upper filesystem
    /// or read-only overlay fallback. `volatile` is for ephemeral single-shot
    /// build `RUN` steps whose upper layer is synced once at build commit
    /// rather than on every in-step `fsync`. The overlay is mounted with
    /// SELinux `context="<mount_label>"` when `mount_label` is `Some`.
    pub fn acquire_opts_labeled(
        &self,
        paths: &Paths,
        id: &str,
        layers: StrList<'_>,
        writable: bool,
        volatile: bool,
        mount_label: Option<&str>,
    ) -> io::Result<PathBuf> {
        self.lease(paths, id, Some(layers), writable, volatile, mount_label)
    }

    /// Diff/commit read the upper directory, without requiring another mount.
    pub fn hold_upper(&self, paths: &Paths, id: &str) -> io::Result<PathBuf> {
        self.lease(paths, id, None, false, false, None)
    }

    /// Give one stopped-receiver restore worker exclusive access to its directory.
    /// Unmount any cached overlay first so rootfs restore can replace the upper.
    pub fn restore_directory(&self, paths: &Paths, id: &str) -> io::Result<Option<PathBuf>> {
        {
            let mut state = self.0.borrow_mut();
            if let Some(root) = state.entries.get(id) {
                if root.users != 0 { return Err(io::Error::other("conflict: receiver filesystem is busy")); }
                if root.mounted {
                    state.workers.enqueue(id);
                    return Ok(None);
                }
            }
        }
        self.hold_upper(paths, id)?;
        self.0.borrow_mut().entries.get_mut(id).unwrap().restoring = true;
        Ok(Some(paths.containers.join(id)))
    }

    fn lease(&self, paths: &Paths, id: &str, layers: Option<StrList<'_>>, writable: bool, volatile: bool, mount_label: Option<&str>) -> io::Result<PathBuf> {
        container::valid_id(id)?;
        let mut state = self.0.borrow_mut();
        if state.entries.get(id).is_some_and(|root| root.restoring) {
            return Err(io::Error::other("conflict: receiver checkpoint restore in progress"));
        }
        if state.entries.get(id).is_some_and(|root| root.remove) {
            return Err(io::Error::new(io::ErrorKind::NotFound, "container is being removed"));
        }
        if state.workers.contains(id) || state.entries.get(id).is_some_and(|root| root.retired.is_some()) {
            return Err(io::Error::new(io::ErrorKind::WouldBlock, asagiri_proto::ROOT_CLEANUP_PENDING));
        }
        // A start that asks for an SELinux label on a root mounted without it
        // (a copy into a created container) or with another one: an idle root
        // is unmounted by its owned worker and the retried start mounts it
        // labeled; a root a copy still uses is refused rather than shared.
        let relabel = layers.is_some().then(|| state.entries.get(id).filter(|root| root.needs_relabel(mount_label)).map(|root| root.users)).flatten();
        if let Some(users) = relabel {
            if users > 0 {
                return Err(io::Error::new(io::ErrorKind::ResourceBusy, "container root is in use by a copy without its SELinux label; retry once the copy ends"));
            }
            state.workers.enqueue(id);
            state.events.push((id.to_owned(), true));
            return Err(io::Error::new(io::ErrorKind::WouldBlock, asagiri_proto::ROOT_CLEANUP_PENDING));
        }
        let mounted = state.entries.get(id).is_some_and(|root| root.mounted);
        let mut lowers = None;
        if let Some(layers) = layers.filter(|_| !mounted) {
            // Do not count a failed mount as a lease. An existing upper-only
            // reader, if any, keeps its own lease unchanged.
            container::mount_rootfs_opts_labeled(paths, id, layers, writable, volatile, mount_label)?;
            lowers = Some(layers.iter().filter_map(|d| super::layers::hex(d).ok().map(str::to_owned)).collect());
        } else if mounted && writable && layers.is_some() {
            // An idle or shared overlay mounted earlier: refuse a writable
            // lease on it once its storage has gone read-only, without
            // counting the lease.
            let base = paths.containers.join(id);
            container::ensure_writable_rootfs(&base, &base.join("rootfs"))?;
        }
        if layers.is_none() {
            // A created container may be diffed or committed before its first
            // start or archive copy has initialized the writable directory.
            std::fs::create_dir_all(paths.containers.join(id).join("upper"))?;
        }
        let root = state.entries.entry(id.to_owned()).or_default();
        root.mounted |= layers.is_some();
        if let Some(lowers) = lowers {
            root.layers = lowers;
            root.mount_label = mount_label.map(str::to_owned);
        }
        root.users += 1;
        Ok(paths.containers.join(id).join(if layers.is_some() { "rootfs" } else { "upper" }))
    }

    pub fn release(&self, id: &str) {
        self.release_lease(id, false);
    }

    /// A completed copy or stopped process may be followed immediately by a
    /// start. Keep its exact overlay until removal, reconciliation or shutdown.
    /// Failed/abandoned copies and failed starts use ordinary release.
    pub fn release_idle(&self, id: &str) {
        self.release_lease(id, true);
    }

    fn release_lease(&self, id: &str, keep_idle: bool) {
        let mut state = self.0.borrow_mut();
        let Some(root) = state.entries.get_mut(id) else { return };
        assert!(root.users > 0, "a filesystem lease must be released exactly once");
        root.restoring = false;
        root.users -= 1;
        if root.users == 0 {
            root.remove |= root.discard_when_idle;
            if keep_idle && root.mounted && !root.remove { return; }
            if root.mounted || root.remove {
                state.workers.enqueue(id);
                state.events.push((id.to_owned(), true));
            } else {
                state.entries.remove(id);
            }
        }
    }

    pub fn remove(&self, id: &str) {
        let mut state = self.0.borrow_mut();
        let root = state.entries.entry(id.to_owned()).or_default();
        root.remove = true;
        if root.users == 0 && root.retired.is_none() { state.workers.enqueue(id); }
        state.events.push((id.to_owned(), true));
    }

    /// Whether container `id`'s overlay root is mounted (a start, a copy,
    /// or an idle root kept for the next one).
    pub fn mounted(&self, id: &str) -> bool {
        self.0.borrow().entries.get(id).is_some_and(|root| root.mounted)
    }

    pub fn removing(&self, id: &str) -> bool {
        self.0.borrow().entries.get(id).is_some_and(|root| root.remove)
    }

    /// Host reconciliation may forget a stopped container without a separate
    /// Remove message. Retire idle roots through the same owned cleanup path.
    /// Active processes and copies remain protected until their leases end,
    /// but remember an omitted ID so their last release cannot cache it again.
    /// A newer snapshot can retain an active root; explicit removal stays set.
    pub fn retain(&self, keep: StrList<'_>) {
        let mut state = self.0.borrow_mut();
        let mut idle = Vec::new();
        for (id, root) in &mut state.entries {
            root.discard_when_idle = !keep.iter().any(|kept| kept == id.as_str());
            if root.users == 0 && root.discard_when_idle { idle.push(id.clone()); }
        }
        drop(state);
        for id in idle { self.remove(&id); }
    }

    pub fn cleaning(&self, id: &str) -> bool {
        let state = self.0.borrow();
        state.workers.contains(id) || state.entries.get(id).is_some_and(|root| root.remove || root.retired.is_some())
    }

    pub fn needs_retry_poll(&self) -> bool { self.0.borrow().workers.needs_retry_poll() }

    pub fn start(&self, paths: &Paths, now: Instant) {
        let mut state = self.0.borrow_mut();
        let State { entries, workers, active, .. } = &mut *state;
        workers.start(now, |id| {
            let remove = entries[id].remove;
            let pid = container::begin_root_cleanup(paths, id, remove)?;
            *active = Some((id.to_owned(), remove));
            Ok(pid)
        });
    }

    pub fn reaped(&self, pid: libc::pid_t, code: i32, now: Instant) -> bool {
        let mut state = self.0.borrow_mut();
        if !state.workers.reaped(pid, code, now) { return false; }
        let (id, removed) = state.active.take().expect("an owned cleanup worker");
        if code == 0 {
            let root = state.entries.get_mut(&id).expect("ID retained through cleanup");
            assert_eq!(root.users, 0);
            root.mounted = false;
            if state.preparing_copies > 0 {
                state.entries.get_mut(&id).expect("retained root").retired = Some(removed);
            } else {
                state.finish(id, removed);
            }
        }
        true
    }

    pub fn events(&self) -> Vec<(String, bool)> {
        std::mem::take(&mut self.0.borrow_mut().events)
    }

    /// unshare initially clones every agent mount. A stopped-copy worker
    /// promptly pivots into its own root and detaches that old tree, then
    /// reports ready. Until then, even a reaped unmount worker may have left
    /// an overlay referenced by this short-lived namespace copy.
    pub fn begin_copy(&self) { self.0.borrow_mut().preparing_copies += 1; }

    pub fn copy_ready(&self) {
        let mut state = self.0.borrow_mut();
        assert!(state.preparing_copies > 0);
        state.preparing_copies -= 1;
        if state.preparing_copies == 0 {
            let ready: Vec<_> = state.entries.iter().filter_map(|(id, root)| root.retired.map(|removed| (id.clone(), removed))).collect();
            for (id, removed) in ready {
                state.entries.get_mut(&id).expect("retired root").retired = None;
                state.finish(id, removed);
            }
        }
    }

    /// Stop admitting retries at the deadline, but always join an active
    /// worker. Live leases are never unmounted by the shutdown fallback.
    pub fn poll_shutdown(&self, paths: &Paths, now: Instant, deadline: Instant) -> bool {
        let mut state = self.0.borrow_mut();
        let State { entries, workers, active, .. } = &mut *state;
        // Completed copies and stopped processes can leave mounted roots with
        // no live user. Reclaim them before shutdown through the same queue.
        for (id, root) in entries.iter() {
            if root.users == 0 && root.retired.is_none() { workers.enqueue(id); }
        }
        workers.poll_shutdown(now, deadline, |id| {
            let remove = entries[id].remove;
            let pid = container::begin_root_cleanup(paths, id, remove)?;
            *active = Some((id.to_owned(), remove));
            Ok(pid)
        })
    }

    pub fn unfinished(&self) -> Vec<String> {
        self.0.borrow().entries.keys().cloned().collect()
    }

    /// Layer hex digests currently held by any overlay mount, including an
    /// idle one kept for the next start and one whose unmount worker has not
    /// been reaped yet.
    pub fn in_use_layers(&self) -> Vec<String> {
        self.0.borrow().entries.values().filter(|r| r.mounted).flat_map(|r| r.layers.iter().cloned()).collect()
    }
}

// Keeper-side roots (CRI node mode). A pod keeper is its own process
// (`--keeper <id>`), so it cannot share the agent's `Roots`; it keeps this
// per-process table of its pod's roots, keyed by `<containers>/<id>`, and
// does the mounting and unmounting in forked roots helpers.

#[derive(Debug, Default, PartialEq)]
struct KeeperRoot {
    users: u32,
    /// Removed (`docker rm`, `--rm`) while in use: its files go with the
    /// last user.
    remove: bool,
    /// SELinux `context=` mount label active on this overlay mount.
    mount_label: Option<String>,
}

/// What letting go of a root leaves to do.
#[derive(Debug, PartialEq)]
enum Left {
    InUse,
    Unmount { remove: bool },
}

#[derive(Default)]
struct Table(HashMap<PathBuf, KeeperRoot>);

impl Table {
    /// True when this user must mount (or remount with a newly requested SELinux `mount_label`).
    fn take(&mut self, base: &Path, _layers: &[&str], mount_label: Option<&str>) -> bool {
        let r = self.0.entry(base.to_owned()).or_default();
        r.users += 1;
        if r.users == 1 {
            r.mount_label = mount_label.map(str::to_owned);
            true
        } else if mount_label.is_some() && r.mount_label.as_deref() != mount_label {
            r.mount_label = mount_label.map(str::to_owned);
            true
        } else {
            false
        }
    }

    /// Undoes a `take` whose mount failed.
    fn forget(&mut self, base: &Path) {
        if let Some(r) = self.0.get_mut(base) {
            r.users = r.users.saturating_sub(1);
            if r.users == 0 && !r.remove {
                self.0.remove(base);
            }
        }
    }

    fn give(&mut self, base: &Path) -> Option<Left> {
        let r = self.0.get_mut(base)?;
        r.users = r.users.saturating_sub(1);
        if r.users > 0 {
            return Some(Left::InUse);
        }
        let remove = r.remove;
        self.0.remove(base);
        Some(Left::Unmount { remove })
    }

    /// True when nobody uses it and its files can go now.
    fn doom(&mut self, base: &Path) -> bool {
        match self.0.get_mut(base) {
            Some(r) if r.users > 0 => {
                r.remove = true;
                false
            }
            _ => {
                self.0.remove(base);
                true
            }
        }
    }
}

thread_local! {
    static TABLE: RefCell<Table> = RefCell::new(Table::default());
}

/// Non-blocking table reservation for keeper-side roots helpers (Piece 3o-1).
/// Returns `true` when the helper must mount (or remount with a new SELinux
/// label), and `false` when the root is already mounted. Performs no disk I/O.
pub fn reserve(base: &Path, layers: &[&str], mount_label: Option<&str>) -> bool {
    TABLE.with_borrow_mut(|t| t.take(base, layers, mount_label))
}

/// Undoes a [`reserve`] whose helper mount failed. Performs no disk I/O.
pub fn forget(base: &Path) {
    TABLE.with_borrow_mut(|t| t.forget(base));
}

/// Non-blocking release for keeper-side roots helpers (Piece 3o-1).
/// Returns `Some(remove)` when the last user released the root and a roots
/// helper must unmount it (and delete its files if `remove` is true).
pub fn give_deferred(base: &Path) -> Option<bool> {
    match TABLE.with_borrow_mut(|t| t.give(base)) {
        Some(Left::Unmount { remove }) => Some(remove),
        None | Some(Left::InUse) => None,
    }
}

/// Non-blocking removal mark for keeper-side roots helpers (Piece 3o-1).
/// Returns `true` when nobody currently uses the root so a roots helper can
/// unmount and remove it immediately; returns `false` when in use (deferred
/// until the last user releases it).
pub fn doom_deferred(base: &Path) -> bool {
    TABLE.with_borrow_mut(|t| t.doom(base))
}

/// Unmounts at once when nothing holds the mount, so the next mount of the
/// same layer never overlaps one still being let go; lazily otherwise. Also
/// unmounts the root's ID-mapped `id-layers` view when there is one.
pub(super) fn unmount(rootfs: &Path) {
    let Ok(t) = sys::cstr(rootfs) else { return };
    // SAFETY: `t` is a valid NUL-terminated string.
    if unsafe { libc::umount2(t.as_ptr(), 0) } != 0 {
        let _ = sys::umount_lazy(rootfs);
    }
    if let Some(base) = rootfs.parent() {
        let id_layers = base.join("id-layers");
        if id_layers.exists() {
            if let Ok(c) = sys::cstr(&id_layers)
                && unsafe { libc::umount2(c.as_ptr(), 0) } != 0
            {
                let _ = sys::umount_lazy(&id_layers);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_use_layers_tracks_mounted_roots_until_release() {
        let roots = Roots::default();
        let h1 = "a".repeat(64);
        let h2 = "b".repeat(64);
        assert!(roots.in_use_layers().is_empty());
        roots.0.borrow_mut().entries.insert("a".into(), Root { users: 1, mounted: true, layers: vec![h1.clone(), h2.clone()], ..Root::default() });
        assert_eq!(roots.in_use_layers(), vec![h1.clone(), h2.clone()]);
        // The last user leaves the overlay idle but mounted: its layers stay.
        roots.0.borrow_mut().entries.get_mut("a").unwrap().users = 0;
        assert_eq!(roots.in_use_layers(), vec![h1, h2]);
        // The unmount worker was reaped: nothing holds them any more.
        roots.0.borrow_mut().entries.get_mut("a").unwrap().mounted = false;
        assert!(roots.in_use_layers().is_empty());
        // An upper-only lease (diff/commit) mounts no lowerdirs.
        roots.0.borrow_mut().entries.insert("b".into(), Root { users: 1, ..Root::default() });
        assert!(roots.in_use_layers().is_empty());
    }

    #[test]
    fn a_newly_requested_selinux_label_mounts_the_root_again() {
        let lbl = "system_u:object_r:container_file_t:s0:c1,c2";
        assert!(!Root::default().needs_relabel(Some(lbl)), "nothing mounted: the first mount takes the label");
        let labeled = Root { users: 1, mounted: true, mount_label: Some(lbl.into()), ..Root::default() };
        assert!(!labeled.needs_relabel(None), "an unlabeled user (docker cp) shares the labeled mount");
        assert!(!labeled.needs_relabel(Some(lbl)), "the same label shares it");
        assert!(labeled.needs_relabel(Some("system_u:object_r:container_file_t:s0:c3,c4")), "another label mounts again");
        // Mounted unlabeled first (docker cp into a stopped container), then started with a label.
        let unlabeled = Root { mounted: true, ..Root::default() };
        assert!(!unlabeled.needs_relabel(None));
        assert!(unlabeled.needs_relabel(Some(lbl)));
    }

    #[test]
    fn keeper_roots_first_user_mounts_and_the_last_unmounts() {
        let (mut t, a) = (Table::default(), Path::new("/c/a"));
        assert!(t.take(a, &[], None), "the container starts: it mounts");
        assert!(!t.take(a, &[], None), "a copy meanwhile uses the same mount");
        assert_eq!(t.give(a), Some(Left::InUse), "the copy ends: still running");
        assert_eq!(t.give(a), Some(Left::Unmount { remove: false }), "the container exits");
        assert_eq!(t.give(a), None, "nothing left to let go");
        assert!(t.take(a, &[], None), "a later start mounts again");
    }

    #[test]
    fn keeper_roots_removed_in_use_go_with_their_last_user() {
        let (mut t, a) = (Table::default(), Path::new("/c/a"));
        assert!(t.doom(a), "not in use: removed now");
        t.take(a, &[], None);
        t.take(a, &[], None);
        assert!(!t.doom(a));
        assert_eq!(t.give(a), Some(Left::InUse));
        assert_eq!(t.give(a), Some(Left::Unmount { remove: true }));
    }

    #[test]
    fn keeper_roots_failed_mount_is_not_counted() {
        let (mut t, a) = (Table::default(), Path::new("/c/a"));
        assert!(t.take(a, &[], None));
        t.forget(a);
        assert!(t.take(a, &[], None), "the next user mounts");
    }

    #[test]
    fn keeper_roots_newly_requested_selinux_label_mounts_again() {
        let (mut t, a) = (Table::default(), Path::new("/c/a"));
        let lbl = "system_u:object_r:container_file_t:s0:c1,c2";
        assert!(t.take(a, &[], Some(lbl)));
        assert!(!t.take(a, &[], None), "an unlabeled user (docker cp) shares the labeled mount");
        assert_eq!(t.give(a), Some(Left::InUse));
        assert_eq!(t.give(a), Some(Left::Unmount { remove: false }));
        assert!(t.take(a, &[], None), "mounted unlabeled first");
        assert!(t.take(a, &[], Some(lbl)), "then acquired with a label: remounts");
    }
}
