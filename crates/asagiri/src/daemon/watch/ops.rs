//! What a change to a Mac path means to a Linux watcher: the inotify ops
//! the guest raises, from what the path was, what it is, and the FSEvents
//! flags that named it.

/// FSEvents' `kFSEventStreamEventFlagMustScanSubDirs`.
pub(super) const MUST_SCAN_SUB_DIRS: u32 = 0x1;
/// FSEvents' `kFSEventStreamEventFlagUserDropped`.
pub(super) const USER_DROPPED: u32 = 0x2;
/// FSEvents' `kFSEventStreamEventFlagKernelDropped`.
pub(super) const KERNEL_DROPPED: u32 = 0x4;
/// Changes under the path were lost.
pub(super) const LOST: u32 = MUST_SCAN_SUB_DIRS | USER_DROPPED | KERNEL_DROPPED;
/// FSEvents' `kFSEventStreamEventFlagItemCreated`.
pub(super) const CREATED: u32 = 0x100;
/// FSEvents' `kFSEventStreamEventFlagItemRemoved`.
pub(super) const REMOVED: u32 = 0x200;
/// FSEvents' `kFSEventStreamEventFlagItemRenamed`.
pub(super) const RENAMED: u32 = 0x800;
/// Every flag that says what happened to an item.
pub(super) const ITEM: u32 = 0xff00;

/// What a path was when last looked at: enough to tell what changed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Meta {
    pub(crate) dir: bool,
    pub(crate) dev: u64,
    pub(crate) ino: u64,
    pub(crate) size: u64,
    pub(crate) mtime: (i64, i64),
    pub(crate) ctime: (i64, i64),
    pub(crate) mode: u32,
    pub(crate) owner: (u32, u32),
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
pub(super) fn ops(was: Option<Meta>, now: Option<Meta>, new: bool, flags: u32) -> Vec<char> {
    let quiet = flags & LOST != 0 && flags & ITEM == 0;
    match (was, now) {
        (None, None) => if flags & (REMOVED | RENAMED) != 0 { vec!['D'] } else { Vec::new() },
        (Some(_), None) => vec!['D'],
        // A file made with content: created, then written, as in the VM.
        (None, Some(n)) if new => if n.dir { vec!['C'] } else { vec!['C', 'M'] },
        // Here before watching began and not seen since: the flags say what
        // happened (a folder gets nothing but its creation: children say more).
        (None, Some(n)) if flags & (CREATED | RENAMED) != 0 => if n.dir { vec!['C'] } else { vec!['C', 'M'] },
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
