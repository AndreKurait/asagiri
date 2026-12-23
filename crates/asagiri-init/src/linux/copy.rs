//! `docker cp`: files into and out of containers, one vsock connection per
//! copy. Each copy runs in a forked child, so a large archive never stalls
//! the event loop. The child chroots into the container (its live root, or a
//! private namespace containing the agent's shared root), so links resolve
//! inside the container and nothing outside it is reachable.

use std::collections::HashMap;
use std::error::Error as StdError;
use std::fs;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use asagiri_proto::layertar::{self, Entry, Kind};
use asagiri_proto::{COPY_PORT, CopySpec, FsEntry, Msg, StrList, copy_flags, copy_op};

use super::container::{self, Paths};
use super::sys;

#[path = "copy_broker.rs"]
mod broker;
pub use broker::{Broker, View};

pub fn listen() -> io::Result<OwnedFd> {
    super::relay::listen_vsock(COPY_PORT)
}

/// No copy or private mount may outlive the agent that owns its paths.
fn die_with_parent(parent: libc::pid_t) {
    // SAFETY: setting this child's own death signal. The second check closes
    // the race where its parent died between fork and prctl.
    unsafe {
        if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) < 0 || libc::getppid() != parent {
            libc::_exit(1);
        }
    }
}

/// Set in a worker that entered a stopped container's root: it mounted only
/// the persistent volumes and binds, so the container's tmpfs mounts are not
/// there for `copy_in` to write into.
static STOPPED_WORKER: AtomicBool = AtomicBool::new(false);

/// Metadata-only and upload replies are held until the private mount is
/// released. Download/export bytes stream directly, with EOF held by the
/// agent's broker until the worker has been reaped.
fn archive_job(conn: &mut fs::File, spec: &CopySpec<'_>) -> io::Result<Vec<u8>> {
    let mut reply = Vec::new();
    match spec.op {
        copy_op::IN => {
            copy_in(conn, spec)?;
            Msg::CopyDone.encode(&mut reply);
        }
        copy_op::STAT => {
            // Only the metadata answer is written: nothing is read back.
            let mut stat = io::Cursor::new(Vec::new());
            copy_out(&mut stat, spec)?;
            reply = stat.into_inner();
        }
        copy_op::OUT => copy_out(conn, spec)?,
        copy_op::EXPORT => export(conn, spec)?,
        copy_op::CHECKPOINT_IMPORT => {
            super::checkpoint::receive(spec.path, spec.layers, || {
                done(conn)?;
                Ok(Chunks::new(conn))
            })?;
            Msg::CopyDone.encode(&mut reply);
        }
        copy_op::CHECKPOINT_ROOTFS => {
            super::checkpoint::restore_rootfs(spec.path, spec.layers)?;
            Msg::CopyDone.encode(&mut reply);
        }
        copy_op::CHECKPOINT_NETWORK_FILES => {
            super::checkpoint::restore_network_files(spec.path)?;
            Msg::CopyDone.encode(&mut reply);
        }
        copy_op::CHECKPOINT_DISCARD => {
            container::valid_id(spec.path)?;
            fs::remove_dir_all(spec.path)?;
            Msg::CopyDone.encode(&mut reply);
        }
        copy_op::CHECKPOINT_EXPORT => {
            done(conn)?;
            export_checkpoint(CheckpointWriter { conn, frame: Vec::new() })?;
            Msg::CopyDone.encode(&mut reply);
        }
        op => return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("unknown copy op {op}"))),
    }
    Ok(reply)
}

/// Copy mounts belong only to the worker. The overlay already belongs to the
/// agent and is shared with every copy and start holding a lease on this ID.
fn enter_stopped(spec: &CopySpec<'_>, paths: &Paths) -> io::Result<()> {
    STOPPED_WORKER.store(true, Ordering::Relaxed);
    // SAFETY: unshare changes only this worker's mount namespace.
    sys::check(unsafe { libc::unshare(libc::CLONE_NEWNS) } as _, "unshare")?;
    sys::remount(c"/", libc::MS_REC | libc::MS_PRIVATE)?;
    let root = paths.containers.join(spec.id).join("rootfs");
    if spec.op != copy_op::EXPORT {
        container::mount_copy_filesystems(&root, spec.mounts)?;
    }
    let c = sys::cstr(&root)?;
    // A chroot alone would keep the worker's inherited mounts of unrelated
    // container roots alive for the whole archive. Detach that old tree now;
    // the broker keeps retirement barriers until this succeeds or we exit.
    // SAFETY: valid paths in this worker's private mount namespace. The root
    // is already an overlay mount, so it can become the namespace's root.
    unsafe {
        sys::check(libc::chdir(c.as_ptr()) as _, "copy root")?;
        sys::check(libc::syscall(libc::SYS_pivot_root, c".".as_ptr(), c".".as_ptr()), "copy pivot_root")?;
        sys::check(libc::umount2(c".".as_ptr(), libc::MNT_DETACH) as _, "copy detach old root")?;
        sys::check(libc::chdir(c"/".as_ptr()) as _, "chdir")?;
    }
    if spec.op == copy_op::IN && spec.flags & copy_flags::READONLY_ROOTFS != 0 {
        // Only the private worker's root mount changes. Writable volumes
        // mounted beneath it retain their own mount flags.
        sys::mount(c"none", c"/", c"none", libc::MS_REMOUNT | libc::MS_BIND | libc::MS_RDONLY, None)?;
    }
    Ok(())
}

/// A mount active in the container's root view, used by `copy_in` to refuse
/// writes into read-only mounts and to overwrite bind-mounted files in place.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MountAccess {
    target: PathBuf,
    ro: bool,
    tmpfs: bool,
}

mod mount_target_bytes;
use mount_target_bytes::mount_target_bytes;

/// Normalizes an absolute mount target path (`"/data/"` → `"/data"`, `"/"` stays `"/"`).
/// The bytes are `mount_target_bytes` (proved: proofs/init-copy-mount-target-bytes.rs).
fn clean_mount_target(target: &str) -> String {
    // Whole names of a str joined by `/` are UTF-8: nothing is replaced.
    String::from_utf8_lossy(&mount_target_bytes(target.as_bytes())).into_owned()
}

/// Pure parsing of `CopySpec::mounts` (no filesystem I/O): validates each line
/// and sorts parent-first, matching `container::parse_mounts`.
fn parse_mount_access(list: StrList<'_>) -> io::Result<Vec<MountAccess>> {
    let mut out = Vec::with_capacity(list.len());
    for m in list.iter() {
        let bad = || io::Error::new(io::ErrorKind::InvalidInput, format!("bad mount {m:?}"));
        let f: Vec<&str> = m.split('\t').collect();
        if !matches!(f.len(), 3 | 4 | 7 | 8) {
            return Err(bad());
        }
        let (src, given_target, words) = (f[0], f[1], f[2]);
        if !given_target.starts_with('/') || given_target.split('/').any(|c| c == "..") {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("bad mount target {given_target}")));
        }
        let flags: Vec<&str> = words.split(',').filter(|w| !w.is_empty()).collect();
        let tmpfs = flags.contains(&"tmpfs");
        if matches!(f.len(), 4 | 8) {
            let Some(sub) = f[f.len() - 1].strip_prefix("subpath=") else {
                return Err(bad());
            };
            container::validate_subpath(sub)?;
            if tmpfs || !src.starts_with("/var/lib/asagiri/volumes/") || src.split('/').any(|c| c == "..") {
                return Err(bad());
            }
        }
        let ro = if tmpfs { container::tmpfs_flags(&flags) & libc::MS_RDONLY != 0 } else { flags.contains(&"ro") };
        out.push(MountAccess { target: PathBuf::from(clean_mount_target(given_target)), ro, tmpfs });
    }
    out.sort_by_key(|m| m.target.components().count());
    Ok(out)
}

/// Resolves each mount's target inside the container chroot so symlinks in
/// mount target paths (e.g. `/var/run/cfg` → `/run/cfg`) match canonicalized
/// destination paths.
fn resolve_mount_targets(access: &mut [MountAccess]) {
    for m in access {
        if let Ok(real) = fs::canonicalize(&m.target) {
            m.target = real;
        }
    }
}

/// Refuses writes when the innermost mount containing `canonical_path` is
/// read-only, or when `canonical_path` is outside every mount and the
/// container has `--read-only`.
fn check_writable(canonical_path: &Path, mounts: &[MountAccess], readonly_rootfs: bool) -> io::Result<()> {
    let innermost = mounts
        .iter()
        .filter(|m| canonical_path == m.target || canonical_path.starts_with(&m.target))
        .max_by_key(|m| m.target.components().count());
    match innermost {
        Some(m) if m.ro => Err(io::Error::new(io::ErrorKind::PermissionDenied, "forbidden: mounted volume is marked read-only")),
        Some(_) => Ok(()),
        None if readonly_rootfs => Err(io::Error::new(io::ErrorKind::PermissionDenied, "forbidden: container rootfs is marked read-only")),
        None => Ok(()),
    }
}

/// Resolves a tar entry's target path under `canonical_dest`, following
/// existing symlinks in parent components (inside the container chroot) while
/// keeping the final component unfollowed (since unpacking replaces a final
/// symlink rather than writing through it).
fn resolve_entry_target(canonical_dest: &Path, entry_path: &Path) -> PathBuf {
    let mut parts: Vec<&std::ffi::OsStr> = Vec::new();
    for c in entry_path.components() {
        match c {
            std::path::Component::Normal(p) => parts.push(p),
            std::path::Component::ParentDir => {
                parts.pop();
            }
            std::path::Component::CurDir | std::path::Component::RootDir | std::path::Component::Prefix(_) => {}
        }
    }
    let Some((last, parents)) = parts.split_last() else {
        return canonical_dest.to_path_buf();
    };
    let mut cur = canonical_dest.to_path_buf();
    let mut exists = true;
    for part in parents {
        cur.push(part);
        if exists {
            match fs::canonicalize(&cur) {
                Ok(real) => cur = real,
                Err(_) => exists = false,
            }
        }
    }
    cur.push(last);
    cur
}

fn is_erofs(e: &io::Error) -> bool {
    if e.raw_os_error() == Some(libc::EROFS) {
        return true;
    }
    let mut cur: Option<&(dyn StdError + 'static)> = e.source();
    while let Some(src) = cur {
        if src.downcast_ref::<io::Error>().is_some_and(|ioe| ioe.raw_os_error() == Some(libc::EROFS)) {
            return true;
        }
        cur = src.source();
    }
    false
}

fn map_erofs(e: io::Error, path: &Path, mounts: &[MountAccess], readonly_rootfs: bool) -> io::Error {
    if !is_erofs(&e) {
        return e;
    }
    match check_writable(path, mounts, readonly_rootfs) {
        Err(ro) => ro,
        Ok(()) => io::Error::new(io::ErrorKind::PermissionDenied, "forbidden: mounted volume is marked read-only"),
    }
}

/// Overwrites an existing bind-mounted regular file in place: `unlink(2)` on a
/// file bind mount fails with `EBUSY`, so `tar::Entry::unpack_in` cannot
/// replace it by remove-and-recreate.
fn unpack_mount_file<R: Read>(entry: &mut tar::Entry<'_, R>, target: &Path, owner: Option<(libc::uid_t, libc::gid_t)>, keep_owners: bool) -> io::Result<()> {
    let c = sys::cstr(target)?;
    // SAFETY: valid NUL-terminated path; O_NOFOLLOW never follows a symlink,
    // and O_NONBLOCK avoids blocking if a FIFO was swapped in.
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_WRONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fresh descriptor owned only here.
    let mut file = fs::File::from(unsafe { OwnedFd::from_raw_fd(fd) });
    // SAFETY: plain zeroed stat filled from our own descriptor.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    sys::check(unsafe { libc::fstat(file.as_raw_fd(), &mut st) } as _, "fstat")?;
    if st.st_mode & libc::S_IFMT != libc::S_IFREG {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "mount target is not a regular file"));
    }
    // SAFETY: valid regular-file descriptor we own.
    sys::check(unsafe { libc::ftruncate(file.as_raw_fd(), 0) } as _, "ftruncate")?;
    io::copy(entry, &mut file)?;
    if let Some((uid, gid)) = owner {
        // SAFETY: valid descriptor we own.
        sys::check(unsafe { libc::fchown(file.as_raw_fd(), uid, gid) } as _, "fchown")?;
    } else if keep_owners && let (Ok(uid), Ok(gid)) = (entry.header().uid(), entry.header().gid()) {
        // SAFETY: valid descriptor we own; best-effort like tar::Archive.
        unsafe { libc::fchown(file.as_raw_fd(), uid as libc::uid_t, gid as libc::gid_t) };
    }
    if let Ok(mode) = entry.header().mode() {
        // SAFETY: valid descriptor we own.
        sys::check(unsafe { libc::fchmod(file.as_raw_fd(), (mode & 0o7777) as libc::mode_t) } as _, "fchmod")?;
    }
    if let Ok(mtime) = entry.header().mtime() {
        let times = [
            libc::timespec { tv_sec: 0, tv_nsec: libc::UTIME_OMIT },
            libc::timespec { tv_sec: mtime as _, tv_nsec: 0 },
        ];
        // SAFETY: valid descriptor and 2-element timespec array.
        unsafe { libc::futimens(file.as_raw_fd(), times.as_ptr()) };
    }
    Ok(())
}

/// Unpacks the archive that follows into `spec.path`, a directory.
fn copy_in(conn: &mut fs::File, spec: &CopySpec<'_>) -> io::Result<()> {
    let dest = std::path::Path::new(spec.path);
    match fs::metadata(dest) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("notdir: extraction point is not a directory: {}", spec.path))),
        Err(_) => return Err(io::Error::new(io::ErrorKind::NotFound, format!("notfound: Could not find the file {} in container {}", spec.path, spec.id))),
    }
    // The kernel resolves symlinks and nested bind mounts in the worker's
    // actual namespace. Check the extraction directory before reading entries.
    let mut mount = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    let path = sys::cstr(dest)?;
    // SAFETY: path is NUL terminated and statvfs initializes mount on success.
    sys::check(unsafe { libc::statvfs(path.as_ptr(), mount.as_mut_ptr()) } as _, "stat extraction mount")?;
    if unsafe { mount.assume_init() }.f_flag & libc::ST_RDONLY != 0 {
        let resolved = fs::canonicalize(dest)?;
        let on_volume = spec.mounts.iter().filter_map(|m| m.split('\t').nth(1))
            .filter_map(|target| fs::canonicalize(target).ok()).any(|target| resolved.starts_with(target));
        let message = if on_volume { "forbidden: mounted volume is marked read-only" } else { "forbidden: container rootfs is marked read-only" };
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, message));
    }
    let canonical_dest = fs::canonicalize(dest)?;
    let readonly_rootfs = spec.flags & copy_flags::READONLY_ROOTFS != 0;
    // The mounts as this worker sees them: a stopped container's tmpfs
    // mounts were not mounted for the copy.
    let mut mounts = parse_mount_access(spec.mounts)?;
    if STOPPED_WORKER.load(Ordering::Relaxed) {
        mounts.retain(|m| !m.tmpfs);
    }
    resolve_mount_targets(&mut mounts);
    // Resolve before extracting anything. Like Docker, an empty Config.User
    // leaves archive ownership unchanged even when copyUIDGID is true.
    let owner = if spec.flags & copy_flags::CONTAINER_USER != 0 && !spec.user.is_empty() {
        Some(container::resolve_user(spec.user)?)
    } else {
        None
    };
    let source: Box<dyn Read + '_> = if spec.flags & copy_flags::CHUNKED != 0 { Box::new(Chunks::new(&mut *conn)) } else { Box::new(&mut *conn) };
    let mut reader = BufReader::with_capacity(256 * 1024, source);
    unpack_in(&mut reader, dest, &canonical_dest, spec.flags, owner, &mounts, readonly_rootfs)?;
    // The archive's trailing padding: read it so the host's writes complete.
    io::copy(&mut reader, &mut io::sink())?;
    Ok(())
}

struct DirectoryTime {
    path: std::path::PathBuf,
    dev: u64,
    ino: u64,
    mtime: i64,
}

impl DirectoryTime {
    fn capture(path: std::path::PathBuf, mtime: u64) -> io::Result<Self> {
        let metadata = fs::symlink_metadata(&path)?;
        let mtime = mtime.try_into().map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "directory timestamp is out of range"))?;
        Ok(Self { path, dev: metadata.dev(), ino: metadata.ino(), mtime })
    }

    fn restore(self) -> io::Result<()> {
        let name = sys::cstr(&self.path)?;
        // SAFETY: a valid path; O_NOFOLLOW prevents a replacement symlink from
        // redirecting this update. O_DIRECTORY also rejects replacement files.
        let fd = unsafe { libc::open(name.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC | libc::O_DIRECTORY | libc::O_NOFOLLOW) };
        if fd < 0 {
            let error = io::Error::last_os_error();
            return match error.raw_os_error() {
                Some(libc::ENOENT | libc::ENOTDIR | libc::ELOOP) => Ok(()),
                _ => Err(error),
            };
        }
        // SAFETY: open returned a fresh, owned descriptor.
        let file = unsafe { fs::File::from_raw_fd(fd) };
        let metadata = file.metadata()?;
        // An entry later in this same archive can replace the directory.
        if metadata.dev() != self.dev || metadata.ino() != self.ino {
            return Ok(());
        }
        let times = [
            libc::timespec { tv_sec: 0, tv_nsec: libc::UTIME_OMIT },
            libc::timespec { tv_sec: self.mtime, tv_nsec: 0 },
        ];
        // SAFETY: a live directory descriptor and two initialized timespecs.
        sys::check(unsafe { libc::futimens(file.as_raw_fd(), times.as_ptr()) } as _, "restore uploaded directory timestamp")?;
        Ok(())
    }
}

/// The path normalization used by tar::Entry::unpack_in. Never let an
/// absolute archive path select a different destination for ownership.
fn copy_target(dest: &std::path::Path, entry: &std::path::Path) -> Option<std::path::PathBuf> {
    let mut target = dest.to_path_buf();
    for part in entry.components() {
        match part {
            std::path::Component::Normal(name) => target.push(name),
            std::path::Component::ParentDir => return None,
            _ => {}
        }
    }
    Some(target)
}

/// Docker replaces existing entries, except that two directories merge.
/// Validate the existing parent before removing anything: tar also checks
/// this before unpacking, but that would be too late for our removal.
fn prepare_copy_target(dest: &std::path::Path, target: &std::path::Path, kind: tar::EntryType, no_overwrite: bool) -> io::Result<()> {
    if target == dest {
        return Ok(());
    }
    let old = match fs::symlink_metadata(target) {
        Ok(old) => old,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let base = fs::canonicalize(dest)?;
    let parent = fs::canonicalize(target.parent().ok_or_else(|| io::Error::other("archive entry has no parent"))?)?;
    if !parent.starts_with(&base) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "archive entry is outside the extraction directory"));
    }
    if no_overwrite && old.is_dir() != kind.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("overwrite: cannot overwrite {} {} with {}", if old.is_dir() { "directory" } else { "non-directory" }, target.display(), if old.is_dir() { "non-directory" } else { "directory" }),
        ));
    }
    if old.is_dir() && kind.is_dir() {
        return Ok(());
    }
    if old.is_dir() { fs::remove_dir_all(target) } else { fs::remove_file(target) }
}

fn chown_entry(path: &std::path::Path, kind: tar::EntryType, owner: (libc::uid_t, libc::gid_t)) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    let name = sys::cstr(path)?;
    // SAFETY: a valid NUL-terminated path in the container's chroot.
    sys::check(unsafe { libc::lchown(name.as_ptr(), owner.0, owner.1) } as _, "chown uploaded file")?;
    // Ownership changes can clear set-ID bits. Restore regular entries'
    // extracted modes afterward, without following symlinks. Hard links
    // share their target's mode and have already been created by tar.
    if !metadata.file_type().is_symlink() && !kind.is_hard_link() {
        fs::set_permissions(path, metadata.permissions())?;
    }
    Ok(())
}

fn unpack_in(
    reader: impl Read,
    dest: &std::path::Path,
    canonical_dest: &std::path::Path,
    flags: u32,
    owner: Option<(libc::uid_t, libc::gid_t)>,
    mounts: &[MountAccess],
    readonly_rootfs: bool,
) -> io::Result<()> {
    let keep_owners = owner.is_none() && flags & copy_flags::KEEP_OWNERS != 0;
    let mut directory_times = Vec::new();
    let mut archive = tar::Archive::new(reader);
    archive.set_preserve_permissions(true);
    archive.set_preserve_mtime(true);
    archive.set_preserve_ownerships(keep_owners);
    archive.set_unpack_xattrs(false);
    archive.set_overwrite(true);
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let target = copy_target(dest, &path);
        let kind = entry.header().entry_type();
        // A "." directory header describes the extraction root. Docker
        // leaves that existing directory's ownership and metadata alone.
        if kind.is_dir() && target.as_deref() == Some(dest) {
            continue;
        }
        let check_path = if !kind.is_pax_global_extensions() && !kind.is_pax_local_extensions() {
            let resolved = resolve_entry_target(canonical_dest, &path);
            check_writable(&resolved, mounts, readonly_rootfs)?;
            Some(resolved)
        } else {
            None
        };
        if let Some(ref resolved) = check_path
            && kind.is_file()
            && mounts.iter().any(|m| m.target == *resolved)
            && fs::symlink_metadata(resolved).is_ok_and(|m| m.file_type().is_file())
        {
            unpack_mount_file(&mut entry, resolved, owner, keep_owners).map_err(|e| map_erofs(e, resolved, mounts, readonly_rootfs))?;
            continue;
        }
        let mtime = if kind.is_dir() { Some(entry.header().mtime()?) } else { None };
        let target_for_err = check_path.as_deref().unwrap_or(canonical_dest);
        if let Some(target) = &target {
            prepare_copy_target(dest, target, kind, flags & copy_flags::NO_OVERWRITE_DIR_NON_DIR != 0)
                .map_err(|e| map_erofs(e, target_for_err, mounts, readonly_rootfs))?;
        }
        if entry.unpack_in(dest).map_err(|e| map_erofs(e, target_for_err, mounts, readonly_rootfs))? {
            if let Some(target) = target
                && !kind.is_pax_global_extensions()
            {
                if let Some(owner) = owner {
                    chown_entry(&target, kind, owner)?;
                }
                if let Some(mtime) = mtime {
                    directory_times.push(DirectoryTime::capture(target, mtime)?);
                }
                // `docker cp` and the classic build's context keep a time of 0.
                super::layers::keep_zero_time(dest, &path, entry.header())?;
            }
        }
    }
    // Creating children changes their parents' mtimes. Restore directory
    // headers after extraction, without following a later replacement link.
    for directory in directory_times {
        directory.restore()?;
    }
    Ok(())
}

/// A `copy_flags::CHUNKED` archive: chunks of `len: u32 LE | bytes`, read
/// as one stream that ends at the empty chunk, with the connection still
/// open for the answer.
struct Chunks<R> {
    inner: R,
    left: u32,
    done: bool,
}

impl<R: Read> Chunks<R> {
    fn new(inner: R) -> Self {
        Chunks { inner, left: 0, done: false }
    }
}

impl<R: Read> Read for Chunks<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.left == 0 {
            if self.done || buf.is_empty() {
                return Ok(0);
            }
            let mut len = [0u8; 4];
            self.inner.read_exact(&mut len)?;
            self.left = u32::from_le_bytes(len);
            self.done = self.left == 0;
        }
        let want = buf.len().min(self.left as usize);
        let n = self.inner.read(&mut buf[..want])?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the archive ended inside a chunk"));
        }
        self.left -= n as u32;
        Ok(n)
    }
}

mod paced_take;
use paced_take::{PACED_CHUNK, paced_take};

/// A `copy_flags::PACED` writer: sends the archive in `<= 64 KiB` chunks
/// (`len: u32 LE | bytes`), waiting for a 1-byte credit ack from the host
/// before sending each chunk, then an empty chunk at the end (#874).
struct PacedWriter<S> {
    conn: S,
    buf: Vec<u8>,
}

impl<S: Read + Write> PacedWriter<S> {
    fn new(conn: S) -> Self {
        let mut buf = Vec::with_capacity(4 + PACED_CHUNK);
        buf.resize(4, 0);
        Self { conn, buf }
    }

    fn flush_chunk(&mut self) -> io::Result<()> {
        let payload = self.buf.len() - 4;
        if payload == 0 {
            return Ok(());
        }
        let mut ack = [0u8; 1];
        self.conn.read_exact(&mut ack)?;
        self.buf[..4].copy_from_slice(&(payload as u32).to_le_bytes());
        self.conn.write_all(&self.buf)?;
        self.buf.truncate(4);
        Ok(())
    }

    fn finish(mut self) -> io::Result<()> {
        self.flush_chunk()?;
        let mut ack = [0u8; 1];
        self.conn.read_exact(&mut ack)?;
        self.conn.write_all(&0u32.to_le_bytes())?;
        Ok(())
    }
}

impl<S: Read + Write> Write for PacedWriter<S> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.is_empty() {
            return Ok(0);
        }
        if self.buf.len() - 4 == PACED_CHUNK {
            self.flush_chunk()?;
        }
        // At most the chunk's room (proved: proofs/init-copy-paced-take.rs).
        let n = paced_take(self.buf.len() - 4, data.len());
        self.buf.extend_from_slice(&data[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flush_chunk()?;
        self.conn.flush()
    }
}

fn stream_tar<S: Read + Write>(conn: &mut S, paced: bool, build: impl FnOnce(&mut tar::Builder<&mut dyn Write>) -> io::Result<()>) -> io::Result<()> {
    if paced {
        let mut w = PacedWriter::new(&mut *conn);
        {
            let mut b = tar::Builder::new(&mut w as &mut dyn Write);
            b.follow_symlinks(false);
            build(&mut b)?;
            b.finish()?;
        }
        w.finish()
    } else {
        let mut w = BufWriter::with_capacity(256 * 1024, &mut *conn);
        {
            let mut b = tar::Builder::new(&mut w as &mut dyn Write);
            b.follow_symlinks(false);
            build(&mut b)?;
            b.finish()?;
        }
        w.flush()
    }
}

/// Answers with the path's metadata; for `OUT` an archive of it follows.
fn copy_out(conn: &mut (impl Read + Write), spec: &CopySpec<'_>) -> io::Result<()> {
    // Docker archives a path with its "." and ".." resolved by name, but
    // stats it as given.
    let cleaned;
    let source = if spec.op == copy_op::OUT && !spec.path.is_empty() {
        cleaned = archived(spec.path);
        cleaned.as_str()
    } else {
        spec.path
    };
    let path = std::path::Path::new(source);
    let meta = fs::symlink_metadata(path)
        .map_err(|_| io::Error::new(io::ErrorKind::NotFound, format!("notfound: Could not find the file {} in container {}", spec.path, spec.id)))?;
    let link = if meta.file_type().is_symlink() { fs::read_link(path)?.to_string_lossy().into_owned() } else { String::new() };
    let name = base(source);
    let entry = FsEntry {
        name,
        mode: meta.mode(),
        size: meta.len(),
        mtime: meta.mtime(),
        mtime_nsec: meta.mtime_nsec() as u32,
        ino: meta.ino(),
    };
    let mut out = Vec::new();
    Msg::CopyStat { entry, link: &link }.encode(&mut out);
    conn.write_all(&out)?;
    if spec.op == copy_op::STAT {
        return Ok(());
    }
    let paced = spec.flags & copy_flags::PACED != 0;
    stream_tar(conn, paced, |b| {
        if meta.is_dir() {
            append_tree(b, path, std::path::Path::new(name))
        } else {
            append_one(b, path, std::path::Path::new(name), &meta)
        }
    })
}

mod base_range;
use base_range::base_range;

/// The last component of `path` as Docker names it: "." and ".." are kept,
/// and the root is "/". Where it lies is `base_range` (proved:
/// proofs/init-copy-base-range.rs); its ends are next to a `/` or at an end
/// of `path`, so they are character boundaries.
fn base(path: &str) -> &str {
    match base_range(path.as_bytes()) {
        Some((start, end)) => &path[start..end],
        None => "/",
    }
}

/// The path an archive is read from: `path` with its dots resolved by name.
/// Where that names nothing, `path` as given, so that every path found
/// before is still found: the window follows a start script's relative
/// link by asking for the link's directory, "..", and the rest, and behind
/// a linked directory (/bin on many images) only the kernel finds that.
fn archived(path: &str) -> String {
    let cleaned = clean(path);
    if fs::symlink_metadata(&cleaned).is_ok() { cleaned } else { path.to_owned() }
}

mod clean_bytes;
use clean_bytes::clean_bytes;

/// `path` from the root, with "." and ".." resolved by name. A final "." (a
/// directory's contents) and a trailing "/" (a link's directory) are kept.
/// The bytes are `clean_bytes` (proved: proofs/init-copy-clean-bytes.rs).
fn clean(path: &str) -> String {
    // Whole names of a str joined by `/` are UTF-8: nothing is replaced.
    String::from_utf8_lossy(&clean_bytes(path.as_bytes())).into_owned()
}

/// Like `append_dir_all`, but sockets (which tar cannot hold) are skipped,
/// and the kernel's /proc and /sys archive as empty directories.
fn append_tree(b: &mut tar::Builder<impl Write>, src: &std::path::Path, name: &std::path::Path) -> io::Result<()> {
    let mut stack = vec![(src.to_path_buf(), name.to_path_buf())];
    while let Some((src, name)) = stack.pop() {
        let meta = fs::symlink_metadata(&src)?;
        append_one(b, &src, &name, &meta)?;
        if meta.is_dir() && !kernel_dir(&src) {
            let mut children: Vec<_> = fs::read_dir(&src)?.flatten().collect();
            children.sort_by_key(|e| e.file_name());
            for e in children.into_iter().rev() {
                stack.push((e.path(), name.join(e.file_name())));
            }
        }
    }
    Ok(())
}

/// Whether `dir` is on the kernel's procfs or sysfs. The filesystem tells,
/// not the path: through a link to the root they have other names.
fn kernel_dir(dir: &std::path::Path) -> bool {
    let Ok(c) = sys::cstr(dir) else { return false };
    // SAFETY: statfs is plain data, all zeroes is a valid value; the path is NUL-terminated.
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statfs(c.as_ptr(), &mut st) }) == 0 && matches!(st.f_type as libc::c_long, libc::PROC_SUPER_MAGIC | libc::SYSFS_MAGIC)
}

fn append_one(b: &mut tar::Builder<impl Write>, src: &std::path::Path, name: &std::path::Path, meta: &fs::Metadata) -> io::Result<()> {
    let ft = meta.file_type();
    if ft.is_socket() {
        return Ok(());
    }
    // A directory's contents under "./" and the root's under "/" keep those names.
    let verbatim = name.as_os_str().as_bytes().starts_with(b"./") || name.has_root();
    if ft.is_file() {
        let mut h = tar::Header::new_gnu();
        h.set_metadata(meta);
        h.set_mode(meta.mode() & 0o7777);
        // Not followed and never waited on: a running container can swap
        // the file for a link or a FIFO between the look above and here.
        let mut f = fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY).open(src)?;
        if !f.metadata()?.is_file() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{} changed while it was copied", src.display())));
        }
        if verbatim {
            return append_contents(b, &mut h, name, None, &mut f);
        }
        return b.append_data(&mut h, name, &mut f);
    }
    if ft.is_dir() || ft.is_symlink() || ft.is_fifo() || ft.is_char_device() || ft.is_block_device() {
        let mut h = tar::Header::new_gnu();
        h.set_metadata(meta);
        h.set_mode(meta.mode() & 0o7777);
        h.set_size(0);
        if ft.is_symlink() {
            let link = fs::read_link(src)?;
            if verbatim {
                return append_contents(b, &mut h, name, Some(&link), io::empty());
            }
            return b.append_link(&mut h, name, link);
        }
        if ft.is_char_device() || ft.is_block_device() {
            let rdev = meta.rdev();
            h.set_device_major(libc::major(rdev))?;
            h.set_device_minor(libc::minor(rdev))?;
        }
        if verbatim {
            return append_contents(b, &mut h, name, None, io::empty());
        }
        return b.append_data(&mut h, name, io::empty());
    }
    Ok(())
}

/// tar's path setter drops "./" and refuses a leading "/". Docker's client
/// needs "./" when it rebases a directory-contents archive into a destination
/// that does not exist, and puts the new name in front of the root's "/".
/// These paths come from append_tree's "." or "/" plus directory entry names.
fn append_contents(b: &mut tar::Builder<impl Write>, h: &mut tar::Header, name: &std::path::Path, link: Option<&std::path::Path>, data: impl Read) -> io::Result<()> {
    fn field(b: &mut tar::Builder<impl Write>, slot: &mut [u8], bytes: &[u8], kind: u8) -> io::Result<()> {
        if bytes.len() > slot.len() {
            let mut long = tar::Header::new_gnu();
            long.set_path("././@LongLink")?;
            long.set_entry_type(tar::EntryType::new(kind));
            long.set_mode(0o644);
            long.set_size(bytes.len() as u64 + 1);
            long.set_cksum();
            b.append(&long, bytes.chain(io::repeat(0).take(1)))?;
        }
        slot.fill(0);
        let count = bytes.len().min(slot.len());
        slot[..count].copy_from_slice(&bytes[..count]);
        Ok(())
    }
    field(b, &mut h.as_old_mut().name, name.as_os_str().as_bytes(), b'L')?;
    if let Some(link) = link {
        field(b, &mut h.as_old_mut().linkname, link.as_os_str().as_bytes(), b'K')?;
    }
    h.set_cksum();
    b.append(h, data)
}

fn done(conn: &mut fs::File) -> io::Result<()> {
    let mut out = Vec::new();
    Msg::CopyDone.encode(&mut out);
    conn.write_all(&out)
}

/// Frames checkpoint bytes so an error after the first chunk cannot be
/// mistaken for a successful archive ending at EOF.
struct CheckpointWriter<'a> {
    conn: &'a mut fs::File,
    frame: Vec<u8>,
}

impl Write for CheckpointWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = bytes.len().min(256 * 1024);
        self.frame.clear();
        Msg::FsData(&bytes[..n]).encode(&mut self.frame);
        self.conn.write_all(&self.frame)?;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> { self.conn.flush() }
}

/// A saved checkpoint: the plain files and folders its capture made, all
/// under `/` (the chroot). Unlike `docker export` it ends at anything it
/// cannot list or read: an archive with a part missing restores nothing.
fn export_checkpoint(conn: CheckpointWriter<'_>) -> io::Result<()> {
    let mut w = BufWriter::with_capacity(256 * 1024, conn);
    {
        let mut tar = tar::Builder::new(&mut w);
        tar.follow_symlinks(false);
        let mut pending = vec![std::path::PathBuf::new()];
        while let Some(dir) = pending.pop() {
            let mut children = fs::read_dir(std::path::Path::new("/").join(&dir))?.collect::<io::Result<Vec<_>>>()?;
            children.sort_by_key(|e| e.file_name());
            for e in children {
                let name = dir.join(e.file_name());
                append_one(&mut tar, &e.path(), &name, &e.metadata()?)?;
                if e.file_type()?.is_dir() {
                    pending.push(name);
                }
            }
        }
        tar.finish()?;
    }
    w.flush()
}

/// `docker export`: everything under `/` (the chroot), entries named
/// without a leading slash, as Docker writes them.
fn export(conn: &mut fs::File, spec: &CopySpec<'_>) -> io::Result<()> {
    done(conn)?;
    let paced = spec.flags & copy_flags::PACED != 0;
    stream_tar(conn, paced, |b| {
        let mut children: Vec<_> = fs::read_dir("/")?.flatten().collect();
        children.sort_by_key(|e| e.file_name());
        for e in children {
            append_tree(b, &e.path(), std::path::Path::new(&e.file_name()))?;
        }
        Ok(())
    })
}

/// An overlay whiteout: a 0:0 character device.
pub(super) fn is_whiteout(m: &fs::Metadata) -> bool {
    m.file_type().is_char_device() && m.rdev() == 0
}

fn is_opaque(path: &std::path::Path) -> bool {
    let Ok(c) = sys::cstr(path) else { return false };
    let mut v = [0u8; 2];
    // SAFETY: valid path and name; reads at most 2 bytes into `v`.
    let n = unsafe { libc::lgetxattr(c.as_ptr(), c"trusted.overlay.opaque".as_ptr(), v.as_mut_ptr().cast(), v.len()) };
    n == 1 && v[0] == b'y'
}

/// An older kernel-default mount may already have left entries whose data
/// exists only in the merged filesystem. Never publish their raw upper bytes
/// as a successful diff/commit: a redirect looks empty and metacopy looks zeroed.
pub(super) fn require_complete_upper(path: &std::path::Path) -> io::Result<()> {
    let c = sys::cstr(path)?;
    for (name, kind) in [(c"trusted.overlay.metacopy", "metadata-only file"), (c"trusted.overlay.redirect", "directory redirect")] {
        // SAFETY: valid paths/names; a null buffer with zero length queries
        // presence and never follows a container-controlled final symlink.
        let n = unsafe { libc::lgetxattr(c.as_ptr(), name.as_ptr(), std::ptr::null_mut(), 0) };
        if n >= 0 {
            return Err(io::Error::new(io::ErrorKind::Unsupported, format!(
                "cannot archive an older overlay {kind} at {}; preserve its mounted filesystem before recreating the container",
                path.display()
            )));
        }
        let error = io::Error::last_os_error();
        if !matches!(error.raw_os_error(), Some(libc::ENODATA | libc::ENOTSUP)) {
            return Err(error);
        }
    }
    Ok(())
}

/// The marker's path in the writable layer.
fn at_marker(rel: &std::path::Path) -> bool {
    rel.as_os_str().as_encoded_bytes() == container::MARKER.to_bytes()
}

/// The marker as the agent made it at start: not a change the container
/// made, so Docker shows it in neither `docker diff` nor a committed layer.
/// Once the container has written to it, or changed its mode or owner, it
/// is a change like any other.
fn is_marker(rel: &std::path::Path, m: &fs::Metadata) -> bool {
    is_marker_attr(rel, m.file_type().is_file(), m.len(), m.mode(), m.uid(), m.gid())
}

mod marker_untouched;
use marker_untouched::marker_untouched;

/// The attributes' part is `marker_untouched` (proved:
/// proofs/init-copy-marker-untouched.rs).
fn is_marker_attr(rel: &std::path::Path, is_file: bool, len: u64, mode: u32, uid: u32, gid: u32) -> bool {
    at_marker(rel) && marker_untouched(is_file, len, mode, uid, gid)
}

fn in_lower_layers(lowers: &[OwnedFd], rel: &std::path::Path) -> bool {
    for l in lowers {
        let Some(rel) = rel.to_str() else { continue };
        let Ok(fd) = super::fsview::open_in(l.as_raw_fd(), rel, libc::O_PATH | libc::O_NOFOLLOW) else { continue };
        // SAFETY: fstat into a zeroed stat on a descriptor we own.
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::fstat(fd.as_raw_fd(), &mut st) } != 0 {
            continue;
        }
        let whiteout = st.st_mode & libc::S_IFMT == libc::S_IFCHR && st.st_rdev == 0;
        return !whiteout;
    }
    false
}

/// `docker diff` and `docker commit`, from the writable layer.
fn layer_job(conn: &mut fs::File, spec: &CopySpec<'_>, paths: &Paths) -> io::Result<()> {
    if spec.layers.is_empty() {
        return reply_error(conn, "no such container");
    }
    // The image's layers, opened before the chroot below; looked up only
    // with every link resolved inside its own layer.
    let lowers: Vec<OwnedFd> = spec
        .layers
        .iter()
        .filter_map(|d| super::layers::dir(&paths.layers, d).ok())
        .filter_map(|d| {
            let c = sys::cstr(&d).ok()?;
            // SAFETY: plain open of a directory; owned right away.
            let fd = unsafe { libc::open(c.as_ptr(), libc::O_PATH | libc::O_DIRECTORY | libc::O_CLOEXEC) };
            // SAFETY: a fresh descriptor when non-negative.
            (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) })
        })
        .collect();
    let in_lower = |rel: &std::path::Path| in_lower_layers(&lowers, rel);
    // A running container writes its upper layer while we walk it, and could
    // swap a directory for a link to `/` between our look and our read
    // (`docker diff`, `commit --pause=false`). Inside a chroot of the layer
    // that link leads back into the layer, as `enter` does for the others.
    let layer = paths.containers.join(spec.id).join("upper");
    // A container that never started has no writable layer yet: nothing
    // changed, and there is nothing to enter (the walk below must not run
    // on this process's own root).
    let fresh = matches!(fs::symlink_metadata(&layer), Err(e) if e.kind() == io::ErrorKind::NotFound);
    if !fresh {
        let c = sys::cstr(&layer)?;
        // SAFETY: valid NUL-terminated paths.
        unsafe {
            sys::check(libc::chroot(c.as_ptr()) as _, "chroot")?;
            sys::check(libc::chdir(c"/".as_ptr()) as _, "chdir")?;
        }
    }
    let upper = std::path::PathBuf::from("/");
    if !fresh {
        require_complete_upper(&upper)?;
    }
    // Every path in the writable layer, parents first.
    let mut entries: Vec<(std::path::PathBuf, fs::Metadata)> = Vec::new();
    let mut stack = if fresh { Vec::new() } else { vec![std::path::PathBuf::new()] };
    while let Some(rel) = stack.pop() {
        let dir = upper.join(&rel);
        let Ok(list) = fs::read_dir(&dir) else { continue };
        let mut names: Vec<_> = list.flatten().collect();
        names.sort_by_key(|e| e.file_name());
        for e in names.into_iter().rev() {
            let r = rel.join(e.file_name());
            let Ok(m) = fs::symlink_metadata(e.path()) else { continue };
            require_complete_upper(&e.path())?;
            // An image's own file at the marker's path is the image's, and
            // one that replaces it is a change.
            if is_marker(&r, &m) && !in_lower(&r) {
                continue;
            }
            if m.is_dir() {
                stack.push(r.clone());
            }
            entries.push((r, m));
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    done(conn)?;
    if spec.op == copy_op::DIFF {
        let mut w = BufWriter::new(&mut *conn);
        for (rel, m) in &entries {
            let kind = if is_whiteout(m) {
                'D'
            } else if in_lower(rel) || at_marker(rel) {
                // Docker has the marker in a layer below the writable one, so
                // one the container has changed is a change, not an addition.
                'C'
            } else {
                'A'
            };
            writeln!(w, "{kind} /{}", rel.display())?;
        }
        return w.flush();
    }
    // An OCI layer: whiteouts become `.wh.name`, opaque directories get `.wh..wh..opq`.
    let mut w = BufWriter::with_capacity(256 * 1024, &mut *conn);
    {
        let mut b = tar::Builder::new(&mut w);
        b.follow_symlinks(false);
        let empty = |b: &mut tar::Builder<_>, name: std::path::PathBuf| -> io::Result<()> {
            let mut h = tar::Header::new_gnu();
            h.set_entry_type(tar::EntryType::Regular);
            h.set_size(0);
            h.set_mode(0o644);
            b.append_data(&mut h, name, io::empty())
        };
        for (rel, m) in &entries {
            if is_whiteout(m) {
                let name = format!(".wh.{}", rel.file_name().map(|n| n.to_string_lossy()).unwrap_or_default());
                empty(&mut b, rel.with_file_name(name))?;
                continue;
            }
            append_one(&mut b, &upper.join(rel), rel, m)?;
            if m.is_dir() && is_opaque(&upper.join(rel)) {
                empty(&mut b, rel.join(".wh..wh..opq"))?;
            }
        }
        b.finish()?;
    }
    w.flush()
}

/// The operations on the layer store itself, which take no container root
/// from the agent (Forge build steps, layer unpacks, packs and deltas; the
/// ids `-`, `layer:<hex>`, `rename:...` and layer digests name no container). None for every
/// other operation. The broker runs these before it asks for a root.
fn store_job(conn: &mut fs::File, spec: &CopySpec<'_>, paths: &Paths) -> Option<io::Result<()>> {
    Some(match spec.op {
        copy_op::STEP_LAYER => step_layer(conn, spec, paths),
        copy_op::STEP_ADOPT => step_adopt(conn, spec, paths),
        copy_op::STEP_ADOPT_EPHEMERAL => step_adopt_ephemeral(conn, spec, paths),
        copy_op::SYNC_LAYERS => sync_layers(conn, spec, paths),
        copy_op::LAYER_DELTA => layer_delta(conn, spec, paths),
        copy_op::LAYER_UNPACK => layer_unpack(conn, spec, paths),
        copy_op::LAYER_XATTRS => layer_xattrs(conn, spec, paths),
        copy_op::PACK_LAYER => pack_layer_job(conn, spec, paths),
        _ => return None,
    })
}

/// `asagiri import`: the writable layer a container had on the engine it came
/// from, as an OCI layer tar (see `copy_op::UPPER`), becomes its own before
/// it ever runs. Writing under the upper dir of a mounted overlay is
/// undefined behaviour to the kernel, so a running container, or one whose
/// root is mounted for a copy, is refused, as is one that has a writable
/// layer already. `in_use` is the agent's answer (see `broker`): the
/// container runs, or its root is mounted.
fn upper_job(conn: &mut fs::File, spec: &CopySpec<'_>, paths: &Paths, in_use: bool) -> io::Result<()> {
    if spec.layers.is_empty() {
        return reply_error(conn, "no such container");
    }
    container::valid_id(spec.id)?;
    if in_use {
        return reply_error(conn, &format!("container {} is in use: its writable layer can only be brought in before it runs", spec.id));
    }
    let base = paths.containers.join(spec.id);
    if fs::read_dir(base.join("upper")).is_ok_and(|mut d| d.next().is_some()) {
        return reply_error(conn, &format!("container {} already has a writable layer of its own", spec.id));
    }
    let source: Box<dyn Read + '_> = if spec.flags & copy_flags::CHUNKED != 0 { Box::new(Chunks::new(&mut *conn)) } else { Box::new(&mut *conn) };
    import_upper(BufReader::with_capacity(256 * 1024, source), &base)?;
    done(conn)
}

/// Unpacks the layer `reader` holds into `<base>/upper`. It is unpacked
/// beside it first and moved in whole, so a copy cut short leaves the
/// container as it was; overlayfs's own attributes are stripped. No plain
/// marker: Asagiri mounts every writable layer with redirects and metacopy
/// off (overlay.rs), so an imported one needs no mark to stay readable.
fn import_upper(mut reader: impl Read, base: &Path) -> io::Result<()> {
    let upper = base.join("upper");
    let staging = base.join("upper.import");
    if let Some(containers_dir) = base.parent() {
        super::rmtree::drain_trash_for_space(containers_dir, super::rmtree::LOW_SPACE_TRASH_THRESHOLD, false);
    }
    fs::create_dir_all(base)?;
    match super::rmtree::remove_tree(&staging) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    fs::create_dir(&staging)?;
    let unpacked = (|| -> io::Result<()> {
        // The root of the container's filesystem takes this directory's
        // mode and owner, as with the `upper` a first start makes.
        fs::set_permissions(&staging, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        super::layers::untar(&mut reader, &staging)?;
        // The archive's trailing padding, so the host's writes complete.
        io::copy(&mut reader, &mut io::sink())?;
        strip_overlay_xattrs(&staging)?;
        // An empty `upper` an earlier copy's mount left goes first.
        match fs::remove_dir(&upper) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        fs::rename(&staging, &upper)
    })();
    if let Err(e) = unpacked {
        let _ = super::rmtree::remove_tree(&staging);
        return Err(e);
    }
    Ok(())
}

/// Removes overlayfs's own attributes (`trusted.overlay.*`: redirects,
/// metacopy, origin) from everything under `root`, keeping the opaque mark
/// `layers::untar` sets for `.wh..wh..opq`. An imported layer is whole
/// files and directories; an attribute an archive carried must not make
/// the mount look elsewhere for them.
fn strip_overlay_xattrs(root: &Path) -> io::Result<()> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let meta = fs::symlink_metadata(&path)?;
        let c = sys::cstr(&path)?;
        let mut names = vec![0u8; 4096];
        let n = loop {
            // SAFETY: valid NUL-terminated path; fills at most `names.len()` bytes.
            let n = unsafe { libc::llistxattr(c.as_ptr(), names.as_mut_ptr().cast(), names.len()) };
            if n >= 0 {
                break n as usize;
            }
            match io::Error::last_os_error() {
                e if e.raw_os_error() == Some(libc::ERANGE) && names.len() < 1 << 20 => names.resize(names.len() * 4, 0),
                e if e.raw_os_error() == Some(libc::ENOTSUP) => break 0,
                e => return Err(e),
            }
        };
        for name in names[..n].split(|b| *b == 0).filter(|name| overlay_own(name)) {
            let name = std::ffi::CString::new(name).map_err(io::Error::other)?;
            // SAFETY: valid NUL-terminated path and attribute name.
            if unsafe { libc::lremovexattr(c.as_ptr(), name.as_ptr()) } != 0 {
                let e = io::Error::last_os_error();
                if e.raw_os_error() != Some(libc::ENODATA) {
                    return Err(e);
                }
            }
        }
        if meta.is_dir() {
            for e in fs::read_dir(&path)? {
                stack.push(e?.path());
            }
        }
    }
    Ok(())
}

/// Whether an extended attribute is one overlayfs reads in an upper dir,
/// other than the opaque mark (proved: proofs/init-copy-overlay-own.rs).
mod overlay_own;
use overlay_own::overlay_own;

/// A build step's layer (`copy_op::STEP_LAYER`), from its upper folder.
/// The layers below are seen as one tree: the layer itself when there is
/// one, else a read-only overlay of them mounted in this child's own mount
/// namespace, gone with the child.
fn step_layer(conn: &mut fs::File, spec: &CopySpec<'_>, paths: &Paths) -> io::Result<()> {
    let (upper, base_dir, precleaned) = if let Some(layer_hex) = spec.id.strip_prefix("layer:") {
        super::layers::hex(layer_hex)?;
        let dir = paths.layers.join(layer_hex);
        if !dir.is_dir() {
            return reply_error(conn, &format!("layer {layer_hex} is not unpacked"));
        }
        let scratch = paths.containers.join(format!("stepdiff-{layer_hex}"));
        (dir, scratch, true)
    } else {
        super::container::valid_id(spec.id)?;
        let b = paths.containers.join(spec.id);
        let u = b.join("upper");
        if !u.is_dir() {
            return reply_error(conn, &format!("step {} has no writable layer", spec.id));
        }
        (u, b, false)
    };
    let mut lowers: Vec<&str> = Vec::new();
    for d in spec.layers.iter() {
        if !super::layers::present(&paths.layers, d) {
            return reply_error(conn, &format!("layer {d} is not unpacked"));
        }
        let h = super::layers::hex(d)?;
        // As mount_rootfs: overlayfs refuses a folder listed twice.
        if !lowers.contains(&h) {
            lowers.push(h);
        }
    }
    let below_cleanup = precleaned && lowers.len() > 1;
    let base = match lowers.len() {
        0 => None,
        1 => Some(super::stepdiff::Base::open(&paths.layers.join(lowers[0]))?),
        _ => {
            let below = base_dir.join("below");
            fs::create_dir_all(&below)?;
            // SAFETY: plain syscalls on this child alone.
            unsafe {
                sys::check(libc::unshare(libc::CLONE_NEWNS) as _, "unshare")?;
            }
            sys::mount(c"none", c"/", c"", libc::MS_REC | libc::MS_PRIVATE, None)?;
            // Relative to the layer store, as mount_rootfs keeps the option short.
            std::env::set_current_dir(&paths.layers)?;
            let lowers: Vec<String> = lowers.iter().map(|l| l.to_string()).collect();
            sys::mount_overlay(&below, &lowers, ",index=off,redirect_dir=nofollow,metacopy=off", libc::MS_RDONLY)?;
            Some(super::stepdiff::Base::open(&below)?)
        }
    };
    done(conn)?;
    let written = {
        let mut out = BufWriter::with_capacity(256 * 1024, ChunkWriter(&mut *conn));
        // The step's mount targets, one per line (see copy_op::STEP_LAYER).
        let mounts: Vec<&[u8]> = spec.path.as_bytes().split(|b| *b == b'\n').filter(|m| !m.is_empty() && *m != b"/").collect();
        // And what Rosetta made, when it ran the step's program.
        let rosetta = !precleaned && super::rosetta::marked(&base_dir);
        super::stepdiff::write_step(&upper, base.as_ref(), &mounts, rosetta, &mut out).and_then(|stubs| {
            out.flush()?;
            if !precleaned {
                // The upper may become the layer itself (STEP_ADOPT): it must
                // hold what the tar holds, so the runtime's stubs go from it too.
                stubs.clean(&upper)?;
            }
            stubs.folder_times(&upper)
        })
    };
    if below_cleanup {
        let _ = sys::umount_lazy(&base_dir.join("below"));
        let _ = super::rmtree::remove_all(&base_dir);
    }
    // The tar's last chunk, then the folder times as chunks of their own.
    conn.write_all(&0u32.to_le_bytes())?;
    match written {
        Ok(times) => {
            ChunkWriter(&mut *conn).write_all(&times)?;
            conn.write_all(&0u32.to_le_bytes())?;
            done(conn)
        }
        Err(e) => {
            conn.write_all(&0u32.to_le_bytes())?;
            reply_error(conn, &asagiri_proto::fmt_err_chain(&e))
        }
    }
}

/// A finished step's writable folder becomes the unpacked layer `spec.path`
/// (its digest) in place, so the next step on it needs no unpack
/// (`copy_op::STEP_ADOPT`). The layer store's own install: its files reach
/// the disk, then it is renamed in, then marked whole.
fn step_adopt(conn: &mut fs::File, spec: &CopySpec<'_>, paths: &Paths) -> io::Result<()> {
    let sync = spec.flags & copy_flags::NO_SYNC == 0;
    if let Some((from_hex, to_digest)) = spec.id.strip_prefix("rename:").and_then(|r| r.split_once(':')) {
        super::layers::hex(from_hex)?;
        let from_dir = paths.layers.join(from_hex);
        if !from_dir.is_dir() {
            return reply_error(conn, &format!("layer {from_hex} is not unpacked"));
        }
        super::layers::adopt_opts(&paths.layers, to_digest, &from_dir, sync)?;
        let _ = fs::remove_file(paths.layers.join(format!("{from_hex}.staging")));
        let _ = fs::remove_file(paths.layers.join(format!("{from_hex}.done")));
        return done(conn);
    }
    super::container::valid_id(spec.id)?;
    let upper = paths.containers.join(spec.id).join("upper");
    if !upper.is_dir() {
        return reply_error(conn, &format!("step {} has no writable layer", spec.id));
    }
    super::layers::adopt_opts(&paths.layers, spec.path, &upper, sync)?;
    done(conn)
}

/// `copy_op::STEP_ADOPT_EPHEMERAL`: validates `upper` metadata, cleans stubs,
/// collects `folder_times`, and moves `upper` -> `layers/<digest>` in place
/// without reading file bodies or generating a tar stream.
fn step_adopt_ephemeral(conn: &mut fs::File, spec: &CopySpec<'_>, paths: &Paths) -> io::Result<()> {
    super::container::valid_id(spec.id)?;
    let Some((digest, mount_targets)) = spec.path.split_once('\n') else {
        return reply_error(conn, "ephemeral adopt requires digest and mount targets");
    };
    let base_dir = paths.containers.join(spec.id);
    let upper = base_dir.join("upper");
    if !upper.is_dir() {
        return reply_error(conn, &format!("step {} has no writable layer", spec.id));
    }
    let mut lowers: Vec<&str> = Vec::new();
    for d in spec.layers.iter() {
        if !super::layers::present(&paths.layers, d) {
            return reply_error(conn, &format!("layer {d} is not unpacked"));
        }
        let h = super::layers::hex(d)?;
        if !lowers.contains(&h) {
            lowers.push(h);
        }
    }
    let base = match lowers.len() {
        0 => None,
        1 => Some(super::stepdiff::Base::open(&paths.layers.join(lowers[0]))?),
        _ => {
            let below = base_dir.join("below");
            fs::create_dir_all(&below)?;
            // SAFETY: plain syscalls on this child alone.
            unsafe {
                sys::check(libc::unshare(libc::CLONE_NEWNS) as _, "unshare")?;
            }
            sys::mount(c"none", c"/", c"", libc::MS_REC | libc::MS_PRIVATE, None)?;
            std::env::set_current_dir(&paths.layers)?;
            let lowers: Vec<String> = lowers.iter().map(|l| l.to_string()).collect();
            sys::mount_overlay(&below, &lowers, ",index=off,redirect_dir=nofollow,metacopy=off", libc::MS_RDONLY)?;
            Some(super::stepdiff::Base::open(&below)?)
        }
    };
    let mounts: Vec<&[u8]> = mount_targets.as_bytes().split(|b| *b == b'\n').filter(|m| !m.is_empty() && *m != b"/").collect();
    let rosetta = super::rosetta::marked(&base_dir);
    let prepared = super::stepdiff::inspect_step_ephemeral(&upper, base.as_ref(), &mounts, rosetta).and_then(|stubs| {
        stubs.clean(&upper)?;
        let times = stubs.folder_times(&upper)?;
        super::layers::adopt_opts(&paths.layers, digest, &upper, false)?;
        Ok(times)
    });
    match prepared {
        Ok(times) => {
            done(conn)?;
            ChunkWriter(&mut *conn).write_all(&times)?;
            conn.write_all(&0u32.to_le_bytes())?;
            done(conn)
        }
        Err(e) => reply_error(conn, &asagiri_proto::fmt_err_chain(&e)),
    }
}

/// `copy_op::SYNC_LAYERS`: commits staged layers (`+digest`) and renames
/// ephemeral builder layers (`-digest`) aside before replying, then unlinks
/// the moved-aside directories after closing the connection.
fn sync_layers(conn: &mut fs::File, spec: &CopySpec<'_>, paths: &Paths) -> io::Result<()> {
    match super::layers::sync_and_promote_deferred(&paths.layers, spec.layers.iter()) {
        Ok(deferred) => {
            // The answer is written whole before the unlinks; the client's
            // end of the connection closes with the broker's (see `broker`).
            let res = done(conn);
            for p in deferred {
                super::rmtree::remove_entry(&p);
            }
            res
        }
        Err(e) => reply_error(conn, &asagiri_proto::fmt_err_chain(&e)),
    }
}

/// `copy_op::LAYER_XATTRS`: xattrs on the unpacked layer's files, each
/// looked up inside the layer, a link never followed.
fn layer_xattrs(conn: &mut fs::File, spec: &CopySpec<'_>, paths: &Paths) -> io::Result<()> {
    if !super::layers::present(&paths.layers, spec.path) {
        return reply_error(conn, &format!("layer {} is not unpacked", spec.path));
    }
    match set_layer_xattrs(&super::layers::dir(&paths.layers, spec.path)?, spec.layers.iter()) {
        Ok(()) => done(conn),
        Err(e) => reply_error(conn, &e),
    }
}

/// `path\tname\thex value` lines onto the tree at `dir`. A name the layer
/// unpacker would not set from an archive (`layers::xattr_from_input`:
/// `trusted.*`) is left out here too.
fn set_layer_xattrs<'a>(dir: &std::path::Path, lines: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let root = super::inroot::open_root(dir).map_err(|e| e.to_string())?;
    for line in lines {
        let mut f = line.splitn(3, '\t');
        let (Some(rel), Some(name), Some(hex)) = (f.next(), f.next(), f.next()) else {
            return Err("bad xattr line".into());
        };
        // Two hex digits per byte; from_str_radix alone would also take "+1".
        let value: Option<Vec<u8>> = (0..hex.len())
            .step_by(2)
            .map(|i| hex.get(i..i + 2).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit())).and_then(|h| u8::from_str_radix(h, 16).ok()))
            .collect();
        let (Some(value), Ok(cname)) = (value, std::ffi::CString::new(name)) else {
            return Err("bad xattr line".into());
        };
        if !super::layers::xattr_from_input(name.as_bytes()) {
            continue;
        }
        let at = match super::inroot::lookup(root.as_fd(), std::path::Path::new(rel)) {
            Ok(fd) => super::inroot::Found { fd, created: false },
            Err(e) => return Err(format!("{rel}: {e}")),
        };
        // SAFETY: a valid NUL-terminated path (the descriptor's magic link), name and value.
        if unsafe { libc::setxattr(at.proc_path().as_ptr(), cname.as_ptr(), value.as_ptr().cast(), value.len(), 0) } != 0 {
            return Err(format!("{rel}: {}", io::Error::last_os_error()));
        }
    }
    Ok(())
}

/// `copy_op::LAYER_UNPACK`: a layer unpacked as its blob arrives, kept
/// only once the host has checked its diff_id.
fn layer_unpack(conn: &mut fs::File, spec: &CopySpec<'_>, paths: &Paths) -> io::Result<()> {
    let Some((digest, media_type)) = spec.path.split_once('\n') else {
        return reply_error(conn, "a layer unpack names its digest and media type");
    };
    let mut chunks = Chunks::new(&mut *conn);
    if super::layers::present(&paths.layers, digest) {
        // Kept only once the host has compared the layer's identity with the
        // image's config, as for a fresh unpack: the diff_id its marker
        // records, or (an older marker records none) the blob's, read whole.
        let diff_id = match super::layers::recorded_diff_id(&paths.layers, digest) {
            Some(d) => io::copy(&mut chunks, &mut io::sink()).map(|_| d),
            None => super::layers::diff_id_of(&mut chunks, digest, media_type),
        };
        io::copy(&mut chunks, &mut io::sink())?;
        let diff_id = match diff_id {
            Ok(d) => d,
            Err(e) => return reply_error(conn, &asagiri_proto::fmt_err_chain(&e)),
        };
        done(conn)?;
        conn.write_all(format!("{diff_id}\n").as_bytes())?;
        let mut answer = [0u8; 1];
        if conn.read_exact(&mut answer).is_ok() && answer[0] == b'y' {
            let _ = super::layers::record_diff_id(&paths.layers, digest, &diff_id);
            return done(conn);
        }
        return reply_error(conn, "dropped: the layer's diff_id is not the image's");
    }
    super::rmtree::drain_trash_for_space(&paths.layers, super::rmtree::LOW_SPACE_TRASH_THRESHOLD, false);
    let unpacked = super::layers::unpack_streamed(&mut chunks, digest, media_type, &paths.layers);
    // Whatever happened, the rest of the blob is read, so the answer lines
    // up; a host that went away leaves nothing behind.
    if let Err(e) = io::copy(&mut chunks, &mut io::sink()) {
        if let Ok((_, folder, _)) = &unpacked {
            let _ = super::rmtree::remove_all(folder);
        }
        return Err(e);
    }
    let (diff_id, folder) = match unpacked {
        Ok((d, f, _)) => (d, f),
        Err(e) => return reply_error(conn, &asagiri_proto::fmt_err_chain(&e)),
    };
    done(conn)?;
    conn.write_all(format!("{diff_id}\n").as_bytes())?;
    let mut answer = [0u8; 1];
    let keep = conn.read_exact(&mut answer).is_ok() && answer[0] == b'y';
    if !keep {
        let _ = super::rmtree::remove_all(&folder);
        return reply_error(conn, "dropped: the layer's diff_id is not the image's");
    }
    let sync = spec.flags & copy_flags::NO_SYNC == 0;
    match super::layers::keep_opts(&paths.layers, digest, &folder, &diff_id, sync) {
        Ok(()) => done(conn),
        Err(e) => {
            let _ = super::rmtree::remove_all(&folder);
            if super::rmtree::is_enospc(&e) {
                super::rmtree::drain_trash_for_space(&paths.layers, 0, true);
            }
            reply_error(conn, &asagiri_proto::fmt_err_chain(&e))
        }
    }
}

/// `copy_op::LAYER_DELTA`: the new layer from the base the guest has and
/// the delta that follows.
fn layer_delta(conn: &mut fs::File, spec: &CopySpec<'_>, paths: &Paths) -> io::Result<()> {
    let Some((base, new)) = spec.path.split_once('\n') else {
        return reply_error(conn, "a layer delta names its base and its new layer");
    };
    let removed: Vec<&str> = spec.layers.iter().collect();
    let mut chunks = Chunks::new(&mut *conn);
    let sync = spec.flags & copy_flags::NO_SYNC == 0;
    let made = super::layers::receive_delta_opts(&mut chunks, base, new, &removed, &paths.layers, sync);
    match made {
        Ok(_) => done(conn),
        Err(e) => reply_error(conn, &asagiri_proto::fmt_err_chain(&e)),
    }
}

/// `copy_op::PACK_LAYER`: validates `spec.id` and its `.done` marker, chroots
/// into `<paths.layers>/<hex>/`, and streams a deterministic OCI tar over
/// `COPY_PORT` (`CopyDone` -> `CHUNKED` stream -> `0u32` -> `CopyDone`).
fn pack_layer_job(conn: &mut fs::File, spec: &CopySpec<'_>, paths: &Paths) -> io::Result<()> {
    let hex = super::layers::hex(spec.id)?;
    let done_mark = paths.layers.join(format!("{hex}.done"));
    if !fs::symlink_metadata(&done_mark).is_ok_and(|m| m.file_type().is_file()) {
        return reply_error(conn, &format!("layer {hex} is not unpacked"));
    }
    let layer_dir = paths.layers.join(hex);
    if !fs::symlink_metadata(&layer_dir).is_ok_and(|m| m.file_type().is_dir()) {
        return reply_error(conn, &format!("layer {hex} is missing"));
    }
    let c = sys::cstr(&layer_dir)?;
    // SAFETY: `c` is a valid NUL-terminated path to the verified layer directory.
    unsafe {
        sys::check(libc::chroot(c.as_ptr()) as _, "chroot")?;
        sys::check(libc::chdir(c"/".as_ptr()) as _, "chdir")?;
    }
    done(conn)?;
    let stream_res = {
        let mut out = BufWriter::with_capacity(256 * 1024, ChunkWriter(&mut *conn));
        pack_layer_dir(Path::new("/"), &mut out).and_then(|()| out.flush())
    };
    conn.write_all(&0u32.to_le_bytes())?;
    match stream_res {
        Ok(()) => done(conn),
        Err(e) => reply_error(conn, &asagiri_proto::fmt_err_chain(&e)),
    }
}

/// Streams the directory tree under `root` as a deterministic OCI layer tar:
/// depth-first sorted lexicographically, translating overlayfs `0:0` char
/// whiteouts and `trusted.overlay.opaque` directories, deduplicating hard links,
/// preserving nanosecond `mtime`, and keeping `security.*` / `user.*` xattrs
/// while stripping `trusted.*`.
fn pack_layer_dir(root: &Path, mut out: impl Write) -> io::Result<()> {
    let mut head = Vec::with_capacity(layertar::BLOCK * 4);
    let mut links: HashMap<(u64, u64), Vec<u8>> = HashMap::new();
    let mut stack: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    if is_opaque(root) {
        head.clear();
        layertar::header(&mut head, &Entry::whiteout(b".wh..wh..opq"));
        out.write_all(&head)?;
    }
    push_sorted_children(root, b"", &mut stack)?;

    while let Some((path, rel)) = stack.pop() {
        let meta = fs::symlink_metadata(&path)?;
        let ft = meta.file_type();
        if ft.is_socket() {
            continue;
        }
        if is_whiteout(&meta) {
            let wh_name = whiteout_rel(&rel);
            head.clear();
            layertar::header(&mut head, &Entry::whiteout(&wh_name));
            out.write_all(&head)?;
            continue;
        }

        let mut kind = if ft.is_dir() {
            Kind::Dir
        } else if ft.is_symlink() {
            Kind::Symlink
        } else if ft.is_char_device() {
            Kind::Char
        } else if ft.is_block_device() {
            Kind::Block
        } else if ft.is_fifo() {
            Kind::Fifo
        } else {
            Kind::File
        };
        let mut link = if kind == Kind::Symlink {
            fs::read_link(&path)?.into_os_string().into_vec()
        } else {
            Vec::new()
        };
        let name = if kind == Kind::Dir { [rel.as_slice(), b"/"].concat() } else { rel.clone() };
        let mut size = if kind == Kind::File { meta.len() } else { 0 };
        if kind != Kind::Dir && meta.nlink() > 1 {
            match links.get(&(meta.dev(), meta.ino())) {
                Some(first) => {
                    kind = Kind::HardLink;
                    link = first.clone();
                    size = 0;
                }
                None => {
                    links.insert((meta.dev(), meta.ino()), name.clone());
                }
            }
        }

        let xattrs = collect_layer_xattrs(&path)?;
        let pax_mtime = format_pax_mtime(meta.mtime(), meta.mtime_nsec());
        let mut records: Vec<(&str, &[u8])> = Vec::with_capacity(xattrs.len() + usize::from(pax_mtime.is_some()));
        if let Some(ref mt) = pax_mtime {
            records.push(("mtime", mt.as_slice()));
        }
        for (k, v) in &xattrs {
            records.push((k.as_str(), v.as_slice()));
        }
        let (devmajor, devminor) = if matches!(kind, Kind::Char | Kind::Block) {
            let rdev = meta.rdev();
            (libc::major(rdev), libc::minor(rdev))
        } else {
            (0, 0)
        };
        let e = Entry {
            name: &name,
            kind,
            link: &link,
            mode: meta.mode() & 0o7777,
            uid: u64::from(meta.uid()),
            gid: u64::from(meta.gid()),
            size,
            mtime: meta.mtime(),
            devmajor,
            devminor,
            records: &records,
        };
        head.clear();
        layertar::header(&mut head, &e);
        out.write_all(&head)?;

        if kind == Kind::File && size > 0 {
            let mut f = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
                .open(&path)?;
            let copied = io::copy(&mut (&mut f).take(size), &mut out)?;
            if copied != size {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    format!("/{} shrank while packing layer", String::from_utf8_lossy(&rel)),
                ));
            }
            out.write_all(&[0u8; layertar::BLOCK][..layertar::padding(size)])?;
        } else if kind == Kind::Dir {
            if is_opaque(&path) {
                let opq = [rel.as_slice(), b"/.wh..wh..opq"].concat();
                head.clear();
                layertar::header(&mut head, &Entry::whiteout(&opq));
                out.write_all(&head)?;
            }
            push_sorted_children(&path, &rel, &mut stack)?;
        }
    }

    out.write_all(&layertar::END)?;
    Ok(())
}

fn push_sorted_children(dir: &Path, rel: &[u8], stack: &mut Vec<(PathBuf, Vec<u8>)>) -> io::Result<()> {
    let mut children: Vec<(Vec<u8>, PathBuf)> = fs::read_dir(dir)?
        .map(|res| {
            let entry = res?;
            let name = entry.file_name().into_vec();
            Ok((name, entry.path()))
        })
        .collect::<io::Result<_>>()?;
    children.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, path) in children.into_iter().rev() {
        let child_rel = if rel.is_empty() { name } else { [rel, b"/", &name].concat() };
        stack.push((path, child_rel));
    }
    Ok(())
}

mod format_pax_mtime;
mod whiteout_rel;
use format_pax_mtime::format_pax_mtime;
use whiteout_rel::whiteout_rel;

fn collect_layer_xattrs(path: &Path) -> io::Result<Vec<(String, Vec<u8>)>> {
    let c = sys::cstr(path)?;
    let mut names = vec![0u8; 4096];
    let n = loop {
        // SAFETY: valid NUL-terminated path; fills at most `names.len()` bytes.
        let n = unsafe { libc::llistxattr(c.as_ptr(), names.as_mut_ptr().cast(), names.len()) };
        if n >= 0 {
            break n as usize;
        }
        let e = io::Error::last_os_error();
        match e.raw_os_error() {
            Some(libc::ENOTSUP | libc::ENODATA) => return Ok(Vec::new()),
            Some(libc::ERANGE) if names.len() < 1 << 20 => names.resize(names.len() * 4, 0),
            _ => return Err(e),
        }
    };
    let mut out = Vec::new();
    for name in names[..n].split(|b| *b == 0).filter(|n| !n.is_empty()) {
        if !super::layers::xattr_from_input(name) {
            continue;
        }
        let Ok(name_str) = std::str::from_utf8(name) else {
            continue;
        };
        let Ok(cname) = std::ffi::CString::new(name) else {
            continue;
        };
        let mut val = vec![0u8; 256];
        let vlen = loop {
            // SAFETY: valid NUL-terminated path and attribute name; fills at most `val.len()` bytes.
            let m = unsafe { libc::lgetxattr(c.as_ptr(), cname.as_ptr(), val.as_mut_ptr().cast(), val.len()) };
            if m >= 0 {
                break Some(m as usize);
            }
            let e = io::Error::last_os_error();
            match e.raw_os_error() {
                Some(libc::ENODATA | libc::ENOTSUP) => break None,
                Some(libc::ERANGE) if val.len() < 1 << 20 => val.resize(val.len() * 4, 0),
                _ => return Err(e),
            }
        };
        if let Some(len) = vlen {
            val.truncate(len);
            out.push((format!("SCHILY.xattr.{name_str}"), val));
        }
    }
    Ok(out)
}

/// Writes each buffer as one `len: u32 LE | bytes` chunk (see `Chunks`).
struct ChunkWriter<'a>(&'a mut fs::File);

impl Write for ChunkWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = buf.len().min(u32::MAX as usize);
        self.0.write_all(&(n as u32).to_le_bytes())?;
        self.0.write_all(&buf[..n])?;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

fn reply_error(conn: &mut fs::File, msg: &str) -> io::Result<()> {
    let mut out = Vec::new();
    Msg::Error(msg).encode(&mut out);
    conn.write_all(&out)
}

fn read_frame(conn: &mut impl Read, buf: &mut Vec<u8>) -> io::Result<()> {
    buf.resize(4, 0);
    conn.read_exact(&mut buf[..4])?;
    let len = asagiri_proto::frame_len(buf[..4].try_into().expect("4 bytes")).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e:?}")))?;
    buf.resize(len, 0);
    conn.read_exact(&mut buf[4..])
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDir(std::path::PathBuf);
    impl Drop for TestDir {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }
    fn test_dir() -> TestDir {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!("asagiri-copy-replace-{}-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&path).unwrap();
        TestDir(path)
    }

    #[test]
    fn directory_timestamps_are_restored_after_children_and_last_header_wins() {
        let tmp = test_dir();
        let first = DirectoryTime::capture(tmp.0.clone(), 1_000_000_000).unwrap();
        let last = DirectoryTime::capture(tmp.0.clone(), 0).unwrap();
        fs::write(tmp.0.join("child"), b"data").unwrap();
        first.restore().unwrap();
        assert_eq!(fs::metadata(&tmp.0).unwrap().mtime(), 1_000_000_000);
        last.restore().unwrap();
        assert_eq!(fs::metadata(&tmp.0).unwrap().mtime(), 0);
    }

    #[test]
    fn directory_timestamp_does_not_follow_a_replacement_symlink() {
        let tmp = test_dir();
        let original = tmp.0.join("original");
        let outside = tmp.0.join("outside");
        fs::create_dir(&original).unwrap();
        fs::create_dir(&outside).unwrap();
        let saved = DirectoryTime::capture(original.clone(), 1_000_000_000).unwrap();
        let before = fs::metadata(&outside).unwrap();
        fs::remove_dir(&original).unwrap();
        std::os::unix::fs::symlink(&outside, &original).unwrap();
        saved.restore().unwrap();
        let after = fs::metadata(&outside).unwrap();
        assert_eq!((before.mtime(), before.mtime_nsec()), (after.mtime(), after.mtime_nsec()));
    }

    #[test]
    fn directory_timestamp_does_not_change_a_different_directory_at_the_same_path() {
        let tmp = test_dir();
        let original = tmp.0.join("original");
        fs::create_dir(&original).unwrap();
        let saved = DirectoryTime::capture(original.clone(), 1_000_000_000).unwrap();
        // Keep the old inode alive so this also tests replacement deterministically.
        fs::rename(&original, tmp.0.join("moved")).unwrap();
        fs::create_dir(&original).unwrap();
        saved.restore().unwrap();
        assert_ne!(fs::metadata(&original).unwrap().mtime(), 1_000_000_000);
    }

    #[test]
    fn archive_replacements_remove_conflicting_entries_but_merge_directories() {
        let tmp = test_dir();
        let target = tmp.0.join("target");
        fs::write(&target, b"old").unwrap();
        prepare_copy_target(&tmp.0, &target, tar::EntryType::Directory, false).unwrap();
        assert!(!target.exists());
        fs::create_dir(&target).unwrap();
        fs::write(target.join("kept"), b"old").unwrap();
        prepare_copy_target(&tmp.0, &target, tar::EntryType::Directory, false).unwrap();
        assert_eq!(fs::read(target.join("kept")).unwrap(), b"old");
        prepare_copy_target(&tmp.0, &target, tar::EntryType::Regular, false).unwrap();
        assert!(!target.exists());
    }

    #[test]
    fn archive_type_guard_leaves_rejected_entries_intact() {
        let tmp = test_dir();
        let target = tmp.0.join("target");
        fs::write(&target, b"old").unwrap();
        let err = prepare_copy_target(&tmp.0, &target, tar::EntryType::Directory, true).unwrap_err();
        assert!(err.to_string().starts_with("overwrite: "));
        assert_eq!(fs::read(&target).unwrap(), b"old");
        fs::remove_file(&target).unwrap();
        fs::create_dir(&target).unwrap();
        fs::write(target.join("kept"), b"old").unwrap();
        assert!(prepare_copy_target(&tmp.0, &target, tar::EntryType::Regular, true).is_err());
        assert_eq!(fs::read(target.join("kept")).unwrap(), b"old");
    }

    #[test]
    fn archive_replacement_does_not_delete_through_a_symlink_outside_destination() {
        let tmp = test_dir();
        let dest = tmp.0.join("dest");
        let outside = tmp.0.join("outside");
        fs::create_dir(&dest).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("kept"), b"untouched").unwrap();
        std::os::unix::fs::symlink(&outside, dest.join("link")).unwrap();
        let err = prepare_copy_target(&dest, &dest.join("link/kept"), tar::EntryType::Regular, false).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read(outside.join("kept")).unwrap(), b"untouched");
        // Replacing the link itself is allowed and must not remove its target.
        prepare_copy_target(&dest, &dest.join("link"), tar::EntryType::Directory, false).unwrap();
        assert!(!dest.join("link").exists());
        assert_eq!(fs::read(outside.join("kept")).unwrap(), b"untouched");
    }

    #[test]
    fn ownership_targets_stay_under_the_extraction_directory() {
        let dest = std::path::Path::new("/upload");
        for path in ["file", "./file", "/file", "//file", "dir//./file"] {
            let expected = if path.starts_with("dir") { "/upload/dir/file" } else { "/upload/file" };
            assert_eq!(copy_target(dest, std::path::Path::new(path)).unwrap(), std::path::Path::new(expected));
        }
        for path in ["../file", "/../file", "dir/../file", "dir/../../file"] {
            assert!(copy_target(dest, std::path::Path::new(path)).is_none(), "{path}");
        }
    }

    #[test]
    fn ownership_override_preserves_file_modes_and_does_not_follow_symlinks() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("asagiri-copy-owner-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("file");
        let link = dir.join("link");
        fs::write(&file, b"secret").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o6751)).unwrap();
        std::os::unix::fs::symlink("file", &link).unwrap();
        let meta = fs::metadata(&file).unwrap();
        chown_entry(&file, tar::EntryType::Regular, (meta.uid(), meta.gid())).unwrap();
        assert_eq!(fs::metadata(&file).unwrap().mode() & 0o7777, 0o6751);
        chown_entry(&link, tar::EntryType::Symlink, (meta.uid(), meta.gid())).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), std::path::Path::new("file"));
        assert_eq!(fs::metadata(&file).unwrap().mode() & 0o7777, 0o6751);
        fs::remove_dir_all(dir).unwrap();
    }

    /// /proc reached through a link to the root, as a container can make
    /// one, archives as the one empty directory. /sys goes the same way.
    #[test]
    fn proc_stays_empty_through_a_link_to_the_root() {
        let base = std::env::temp_dir().join(format!("asagiri-copy-proc-link-{}", std::process::id()));
        let link = base.join("root");
        let _ = fs::remove_file(&link);
        let _ = fs::remove_dir(&base);
        fs::create_dir(&base).unwrap();
        std::os::unix::fs::symlink("/", &link).unwrap();
        assert!(kernel_dir(&link.join("proc")) && !kernel_dir(&base));
        let mut bytes = Vec::new();
        {
            let mut archive = tar::Builder::new(&mut bytes);
            append_tree(&mut archive, &link.join("proc"), std::path::Path::new("proc")).unwrap();
            archive.finish().unwrap();
        }
        let mut archive = tar::Archive::new(bytes.as_slice());
        let got: Vec<_> = archive.entries().unwrap().map(|entry| entry.unwrap().path().unwrap().into_owned()).collect();
        assert_eq!(got, [std::path::Path::new("proc")]);
        fs::remove_file(&link).unwrap();
        fs::remove_dir(&base).unwrap();
    }

    #[test]
    fn tar_modes_keep_permissions_without_posix_file_type_bits() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("asagiri-copy-modes-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&dir).unwrap();
        // Removed even when an assertion below fails.
        struct Tmp(std::path::PathBuf);
        impl Drop for Tmp {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _tmp = Tmp(dir.clone());
        fs::write(dir.join("file"), b"contents").unwrap();
        fs::set_permissions(dir.join("file"), fs::Permissions::from_mode(0o6751)).unwrap();
        fs::create_dir(dir.join("dir")).unwrap();
        fs::set_permissions(dir.join("dir"), fs::Permissions::from_mode(0o1750)).unwrap();
        std::os::unix::fs::symlink("file", dir.join("link")).unwrap();
        let mut builder = tar::Builder::new(Vec::new());
        for name in ["file", "dir", "link"] {
            let src = dir.join(name);
            append_one(&mut builder, &src, std::path::Path::new(name), &fs::symlink_metadata(&src).unwrap()).unwrap();
        }
        let bytes = builder.into_inner().unwrap();
        let got: Vec<_> = tar::Archive::new(bytes.as_slice()).entries().unwrap().map(|entry| {
            let entry = entry.unwrap();
            (entry.header().mode().unwrap(), entry.header().entry_type())
        }).collect();
        assert_eq!(got, [(0o6751, tar::EntryType::Regular), (0o1750, tar::EntryType::Directory), (0o777, tar::EntryType::Symlink)]);
    }

    /// `asagiri import` (#410): a writable layer from another engine becomes
    /// the container's `upper`, whiteouts and opaque marks as overlayfs reads
    /// them, owners and links kept, overlayfs's own attributes gone, marked
    /// plain; one cut short leaves nothing behind.
    #[test]
    fn an_imported_writable_layer_becomes_the_upper_dir_whole() {
        // SAFETY: a plain getter.
        if unsafe { libc::geteuid() } != 0 {
            eprintln!("skipped: needs root for owners, whiteouts and trusted attributes");
            return;
        }
        let base = std::env::temp_dir().join(format!("asagiri-import-upper-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let layer = |cut: bool| {
            let mut b = tar::Builder::new(Vec::new());
            let h = |kind: tar::EntryType, size: u64, mode: u32, owner: u64| {
                let mut h = tar::Header::new_ustar();
                h.set_entry_type(kind);
                h.set_size(size);
                h.set_mode(mode);
                h.set_uid(owner);
                h.set_gid(owner);
                h.set_mtime(1_700_000_000);
                h
            };
            b.append_data(&mut h(tar::EntryType::Directory, 0, 0o750, 1000), "added/", io::empty()).unwrap();
            b.append_pax_extensions([("SCHILY.xattr.trusted.overlay.redirect", &b"/elsewhere"[..])]).unwrap();
            b.append_data(&mut h(tar::EntryType::Regular, 5, 0o640, 1000), "added/file", &b"hello"[..]).unwrap();
            b.append_link(&mut h(tar::EntryType::Symlink, 0, 0o777, 0), "link", "added/file").unwrap();
            b.append_data(&mut h(tar::EntryType::Directory, 0, 0o755, 0), "etc/", io::empty()).unwrap();
            b.append_data(&mut h(tar::EntryType::Regular, 0, 0o644, 0), "etc/.wh.gone", io::empty()).unwrap();
            b.append_data(&mut h(tar::EntryType::Regular, 4, 0o644, 0), "etc/motd", &b"new\n"[..]).unwrap();
            b.append_data(&mut h(tar::EntryType::Directory, 0, 0o755, 0), "again/", io::empty()).unwrap();
            b.append_data(&mut h(tar::EntryType::Regular, 0, 0o644, 0), "again/.wh..wh..opq", io::empty()).unwrap();
            let mut bytes = b.into_inner().unwrap();
            if cut {
                // Inside the first file's body.
                bytes.truncate(512 * 4 + 2);
            }
            bytes
        };

        // Cut short: an error, and neither `upper` nor its staging is left.
        assert!(import_upper(&layer(true)[..], &base).is_err());
        assert!(!base.join("upper").exists() && !base.join("upper.import").exists());

        // An empty `upper` (an earlier copy's mount made it) is taken over.
        fs::create_dir_all(base.join("upper")).unwrap();
        import_upper(&layer(false)[..], &base).unwrap();
        let upper = base.join("upper");
        let meta = |p: &str| fs::symlink_metadata(upper.join(p)).unwrap();
        assert!(!base.join("upper.import").exists());
        assert_eq!(meta("").mode() & 0o7777, 0o755);
        let added = meta("added");
        assert_eq!((added.uid(), added.gid(), added.mode() & 0o7777, added.mtime()), (1000, 1000, 0o750, 1_700_000_000));
        let file = meta("added/file");
        assert_eq!((file.uid(), file.gid(), file.mode() & 0o7777), (1000, 1000, 0o640));
        assert_eq!(fs::read(upper.join("added/file")).unwrap(), b"hello");
        assert_eq!(fs::read_link(upper.join("link")).unwrap(), Path::new("added/file"));
        assert_eq!(fs::read(upper.join("etc/motd")).unwrap(), b"new\n");
        assert!(is_whiteout(&meta("etc/gone")), "a 0:0 character device");
        assert!(!upper.join("etc/.wh.gone").exists());
        assert!(is_opaque(&upper.join("again")));
        assert!(!upper.join("again/.wh..wh..opq").exists());
        let c = sys::cstr(upper.join("added/file")).unwrap();
        // SAFETY: valid path and name; a size query.
        let redirect = unsafe { libc::lgetxattr(c.as_ptr(), c"trusted.overlay.redirect".as_ptr(), std::ptr::null_mut(), 0) };
        assert!(redirect < 0, "overlayfs's own attribute stripped");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn contents_keep_dot_prefix_and_long_names() {
        for length in [4, 98, 99, 100, 101, 255] {
            let name = format!("./{}", "a".repeat(length));
            let link = "../".to_owned() + &"b".repeat(length);
            let mut bytes = Vec::new();
            {
                let mut archive = tar::Builder::new(&mut bytes);
                let mut header = tar::Header::new_gnu();
                header.set_entry_type(tar::EntryType::Symlink);
                header.set_size(0);
                append_contents(&mut archive, &mut header, std::path::Path::new(&name), Some(std::path::Path::new(&link)), io::empty()).unwrap();
                archive.finish().unwrap();
            }
            let mut archive = tar::Archive::new(bytes.as_slice());
            let mut entries = archive.entries().unwrap();
            let entry = entries.next().unwrap().unwrap();
            assert_eq!(entry.path_bytes().as_ref(), name.as_bytes());
            assert_eq!(entry.link_name_bytes().unwrap().as_ref(), link.as_bytes());
            assert!(entries.next().is_none());
        }
    }

    #[test]
    fn archived_paths_resolve_dots_by_name_and_stats_keep_them() {
        for (path, cleaned, name) in [
            ("/t/dir", "/t/dir", "dir"),
            ("/t/dir/", "/t/dir/", "dir"),
            ("/t/dir/.", "/t/dir/.", "."),
            ("/t/dir/./", "/t/dir/./", "."),
            ("/t/dir//.", "/t/dir/.", "."),
            ("/t/dir/sub/..", "/t/dir", "dir"),
            ("/t/dir/sub/../", "/t/dir/", "dir"),
            ("/t/dir/sub/../.", "/t/dir/.", "."),
            ("/t/link/../dir", "/t/dir", "dir"),
            ("t/dir/..", "/t", "t"),
            ("../../t/dir/.", "/t/dir/.", "."),
            ("/", "/", "/"),
            ("//", "/", "/"),
            ("/.", "/.", "."),
            ("/..", "/", "/"),
            ("/etc/..", "/", "/"),
            ("/etc/../.", "/.", "."),
            (".", "/.", "."),
            ("..", "/", "/"),
        ] {
            assert_eq!(clean(path), cleaned, "{path}");
            assert_eq!(base(cleaned), name, "{path}");
        }
        for (path, name) in [("/t/dir/sub/..", ".."), ("/t/dir/sub/../", ".."), ("/t/dir/.", "."), ("/t/dir/", "dir"), ("/", "/"), ("//", "/"), ("/..", "..")] {
            assert_eq!(base(path), name, "{path}");
        }
    }

    #[test]
    fn a_path_only_the_kernel_finds_is_archived_as_given() {
        let dir = std::env::temp_dir().join(format!("asagiri-archived-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("usr/bin")).unwrap();
        fs::create_dir_all(dir.join("usr/share")).unwrap();
        fs::create_dir_all(dir.join("share")).unwrap();
        fs::write(dir.join("usr/share/start.sh"), "").unwrap();
        fs::write(dir.join("usr/share/both"), "").unwrap();
        fs::write(dir.join("share/both"), "").unwrap();
        std::os::unix::fs::symlink("usr/bin", dir.join("bin")).unwrap();
        let at = |rest: &str| format!("{}/{rest}", dir.display());
        // By name this is share/start.sh, which is not there: the kernel's stays.
        assert_eq!(archived(&at("bin/../share/start.sh")), at("bin/../share/start.sh"));
        // Where the path by name is there, it is the one, as in Docker.
        assert_eq!(archived(&at("bin/../share/both")), at("share/both"));
        assert_eq!(archived(&at("usr/bin/..")), at("usr"));
        // Nothing either way: the path as given, for the error to name.
        assert_eq!(archived(&at("bin/../none")), at("bin/../none"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn root_and_contents_entries_keep_their_prefix() {
        let root = std::path::Path::new("/");
        let meta = fs::symlink_metadata(root).unwrap();
        let names = ["/", "/etc", ".", "./etc", "etc"];
        let mut bytes = Vec::new();
        {
            let mut archive = tar::Builder::new(&mut bytes);
            for name in names {
                append_one(&mut archive, root, std::path::Path::new(name), &meta).unwrap();
            }
            archive.finish().unwrap();
        }
        let mut archive = tar::Archive::new(bytes.as_slice());
        let got: Vec<_> = archive.entries().unwrap().map(|entry| String::from_utf8(entry.unwrap().path_bytes().into_owned()).unwrap()).collect();
        assert_eq!(got, names);
    }

    /// The marker is skipped only as the agent made it: empty, 0755 and
    /// root's. A changed mode or content is the container's change.
    #[test]
    fn a_changed_marker_is_not_the_engines() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("asagiri-diff-marker-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join(".dockerenv");
        let name = std::path::Path::new(".dockerenv");
        fs::write(&file, b"").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        let m = fs::symlink_metadata(&file).unwrap();
        assert_eq!(is_marker(name, &m), m.uid() == 0 && m.gid() == 0);
        assert!(!is_marker(std::path::Path::new("etc/.dockerenv"), &m));
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(!is_marker(name, &fs::symlink_metadata(&file).unwrap()));
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(&file, b"x").unwrap();
        assert!(!is_marker(name, &fs::symlink_metadata(&file).unwrap()));
        fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn chunks_end_at_the_empty_chunk_and_leave_the_rest() {
        let wire = [&3u32.to_le_bytes()[..], b"abc", &2u32.to_le_bytes(), b"de", &0u32.to_le_bytes(), b"after"].concat();
        let mut conn = &wire[..];
        let mut got = Vec::new();
        Chunks::new(&mut conn).read_to_end(&mut got).unwrap();
        assert_eq!(got, b"abcde");
        assert_eq!(conn, b"after");
    }

    /// A COPY's xattrs set on a layer (`LAYER_XATTRS`) follow the layer
    /// unpacker's rule: `trusted.*` (an overlay opaque mark, a redirect) is
    /// never set from input; `user.*` is. Run as root (trusted.* needs it),
    /// or it checks nothing about them.
    #[test]
    fn layer_xattrs_never_set_trusted_names() {
        let d = std::env::temp_dir().join(format!("asagiri-copy-xattrs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("dir")).unwrap();
        fs::write(d.join("f"), "").unwrap();
        let lines = ["dir\ttrusted.overlay.opaque\t79", "f\ttrusted.overlay.metacopy\t", "dir\ttrusted.overlay.redirect\t2f657463", "f\tuser.kept\t31"];
        set_layer_xattrs(&d, lines.iter().copied()).unwrap();
        let get = |p: &str, n: &std::ffi::CStr| {
            let c = std::ffi::CString::new(d.join(p).as_os_str().as_encoded_bytes()).unwrap();
            let mut v = [0u8; 16];
            // SAFETY: valid strings, a buffer of that length.
            let n = unsafe { libc::lgetxattr(c.as_ptr(), n.as_ptr(), v.as_mut_ptr().cast(), v.len()) };
            (n >= 0).then(|| v[..n as usize].to_vec())
        };
        assert_eq!(get("dir", c"trusted.overlay.opaque"), None);
        assert_eq!(get("dir", c"trusted.overlay.redirect"), None);
        assert_eq!(get("f", c"trusted.overlay.metacopy"), None);
        assert_eq!(get("f", c"user.kept"), Some(b"1".to_vec()));
        let _ = fs::remove_dir_all(&d);
    }

    /// An xattr value is two hex digits per byte, nothing else: a sign that
    /// `u8::from_str_radix` would take ("+1" as 0x01) is a bad line.
    #[test]
    fn layer_xattr_values_are_only_hex_digits() {
        let d = std::env::temp_dir().join(format!("asagiri-copy-xattr-hex-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("f"), "").unwrap();
        for line in ["f\tuser.x\t+1", "f\tuser.x\t+f", "f\tuser.x\t31+1", "f\tuser.x\t-1", "f\tuser.x\t3"] {
            assert_eq!(set_layer_xattrs(&d, std::iter::once(line)), Err("bad xattr line".to_string()), "{line}");
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn chunks_cut_short_are_an_error() {
        let wire = [&5u32.to_le_bytes()[..], b"ab"].concat();
        let err = Chunks::new(&wire[..]).read_to_end(&mut Vec::new()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn unpack_in_keeps_owners_and_does_not_chown_symlink_targets() {
        // SAFETY: a plain getter.
        if unsafe { libc::geteuid() } != 0 {
            eprintln!("skipped: needs root to keep owners");
            return;
        }
        let dest = std::env::temp_dir().join(format!("asagiri-copy-owners-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dest);
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("target"), b"stay").unwrap();
        std::os::unix::fs::symlink("target", dest.join("replaced")).unwrap();

        let mut b = tar::Builder::new(Vec::new());
        let h = |kind: tar::EntryType, size: u64, mode: u32| {
            let mut h = tar::Header::new_gnu();
            h.set_entry_type(kind);
            h.set_size(size);
            h.set_mode(mode);
            h.set_uid(1234);
            h.set_gid(1235);
            h.set_mtime(1_700_000_000);
            h.set_cksum();
            h
        };
        b.append_data(&mut h(tar::EntryType::Directory, 0, 0o750), "dir", &[][..]).unwrap();
        b.append_data(&mut h(tar::EntryType::Regular, 3, 0o600), "dir/owned.pem", &b"key"[..]).unwrap();
        b.append_link(&mut h(tar::EntryType::Symlink, 0, 0o777), "link", "target").unwrap();
        b.append_data(&mut h(tar::EntryType::Regular, 3, 0o640), "replaced", &b"new"[..]).unwrap();
        let bytes = b.into_inner().unwrap();

        unpack_in(&bytes[..], &dest, &dest, copy_flags::KEEP_OWNERS, None, &[], false).unwrap();

        let meta = |p: &str| fs::symlink_metadata(dest.join(p)).unwrap();
        let dir = meta("dir");
        assert_eq!((dir.uid(), dir.gid(), dir.mode() & 0o777), (1234, 1235, 0o750));
        let pem = meta("dir/owned.pem");
        assert_eq!((pem.uid(), pem.gid(), pem.mode() & 0o777), (1234, 1235, 0o600));
        assert_eq!(fs::read(dest.join("dir/owned.pem")).unwrap(), b"key");
        let link = meta("link");
        assert!(link.file_type().is_symlink());
        assert_eq!((link.uid(), link.gid()), (1234, 1235));
        let replaced = meta("replaced");
        assert!(replaced.file_type().is_file());
        assert_eq!((replaced.uid(), replaced.gid(), replaced.mode() & 0o777), (1234, 1235, 0o640));
        assert_eq!(fs::read(dest.join("replaced")).unwrap(), b"new");
        let target = meta("target");
        assert_eq!((target.uid(), target.gid()), (0, 0));
        assert_eq!(fs::read(dest.join("target")).unwrap(), b"stay");

        unpack_in(&bytes[..], &dest, &dest, copy_flags::KEEP_OWNERS, Some((2375, 2376)), &[], false).unwrap();
        assert_eq!((meta("dir").uid(), meta("dir").gid()), (2375, 2376));
        assert_eq!((meta("dir/owned.pem").uid(), meta("dir/owned.pem").gid(), meta("dir/owned.pem").mode() & 0o777), (2375, 2376, 0o600));
        assert_eq!((meta("link").uid(), meta("link").gid()), (2375, 2376));
        assert_eq!((meta("target").uid(), meta("target").gid()), (0, 0));

        let _ = fs::remove_dir_all(&dest);
    }

    #[test]
    fn only_an_untouched_root_marker_is_skipped_by_diff_and_commit() {
        use std::os::unix::fs::PermissionsExt;

        let p = std::path::Path::new;
        assert!(is_marker_attr(p(".dockerenv"), true, 0, 0o100755, 0, 0));
        assert!(!is_marker_attr(p("sub/.dockerenv"), true, 0, 0o100755, 0, 0));
        assert!(!is_marker_attr(p("added"), true, 0, 0o100755, 0, 0));
        assert!(!is_marker_attr(p(".dockerenv"), false, 0, 0o120755, 0, 0));
        assert!(!is_marker_attr(p(".dockerenv"), true, 2, 0o100755, 0, 0));
        // `chmod 600 /.dockerenv`, `rm && touch` (0644), or special mode bits.
        assert!(!is_marker_attr(p(".dockerenv"), true, 0, 0o100600, 0, 0));
        assert!(!is_marker_attr(p(".dockerenv"), true, 0, 0o100644, 0, 0));
        assert!(!is_marker_attr(p(".dockerenv"), true, 0, 0o101755, 0, 0));
        assert!(!is_marker_attr(p(".dockerenv"), true, 0, 0o104755, 0, 0));
        // `chown 1000:1000 /.dockerenv` (or uid-only / gid-only changes).
        assert!(!is_marker_attr(p(".dockerenv"), true, 0, 0o100755, 1000, 0));
        assert!(!is_marker_attr(p(".dockerenv"), true, 0, 0o100755, 0, 1000));
        assert!(!is_marker_attr(p(".dockerenv"), true, 0, 0o100755, 1000, 1000));

        let base = std::env::temp_dir().join(format!("asagiri-copy-marker-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("sub")).unwrap();
        let meta = |rel: &str| fs::symlink_metadata(base.join(rel)).unwrap();

        fs::write(base.join(".dockerenv"), b"").unwrap();
        fs::set_permissions(base.join(".dockerenv"), fs::Permissions::from_mode(0o755)).unwrap();
        let m = meta(".dockerenv");
        assert_eq!(is_marker(p(".dockerenv"), &m), m.uid() == 0 && m.gid() == 0);
        assert!(!is_marker(p("sub/.dockerenv"), &m));
        assert!(!is_marker(p("added"), &m));

        fs::set_permissions(base.join(".dockerenv"), fs::Permissions::from_mode(0o600)).unwrap();
        assert!(!is_marker(p(".dockerenv"), &meta(".dockerenv")));

        fs::set_permissions(base.join(".dockerenv"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(base.join(".dockerenv"), b"hi").unwrap();
        assert!(!is_marker(p(".dockerenv"), &meta(".dockerenv")));

        fs::remove_file(base.join(".dockerenv")).unwrap();
        std::os::unix::fs::symlink("/outside", base.join(".dockerenv")).unwrap();
        assert!(!is_marker(p(".dockerenv"), &meta(".dockerenv")));

        fs::remove_file(base.join(".dockerenv")).unwrap();
        fs::create_dir(base.join(".dockerenv")).unwrap();
        assert!(!is_marker(p(".dockerenv"), &meta(".dockerenv")));

        // Truncating an image-provided `/.dockerenv` to 0 bytes leaves an empty
        // `0755 0:0` file in `upper`, which must not be skipped when a lower
        // layer already has `/.dockerenv`.
        let lower_clean = base.join("lower-clean");
        let lower_image = base.join("lower-image");
        fs::create_dir_all(&lower_clean).unwrap();
        fs::create_dir_all(&lower_image).unwrap();
        fs::write(lower_image.join(".dockerenv"), b"from-image\n").unwrap();
        let open_dir = |dir: &std::path::Path| {
            let c = sys::cstr(dir).unwrap();
            // SAFETY: plain open of a temp directory we just created.
            let fd = unsafe { libc::open(c.as_ptr(), libc::O_PATH | libc::O_DIRECTORY | libc::O_CLOEXEC) };
            assert!(fd >= 0);
            // SAFETY: fresh descriptor.
            unsafe { OwnedFd::from_raw_fd(fd) }
        };
        let clean_lowers = [open_dir(&lower_clean)];
        let image_lowers = [open_dir(&lower_image)];
        assert!(!in_lower_layers(&clean_lowers, p(".dockerenv")));
        assert!(in_lower_layers(&image_lowers, p(".dockerenv")));
        let skip = |lowers: &[OwnedFd]| is_marker_attr(p(".dockerenv"), true, 0, 0o100755, 0, 0) && !in_lower_layers(lowers, p(".dockerenv"));
        assert!(skip(&clean_lowers));
        assert!(!skip(&image_lowers));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn parse_mount_access_sorts_parents_first_and_tracks_ro_and_tmpfs() {
        let mut buf = Vec::new();
        asagiri_proto::encode_copy(
            &mut buf,
            copy_op::IN,
            "c1",
            "/",
            0,
            &["sha256:a"],
            "",
            &[
                "/v/sub\t/app/sub/\tro",
                "/var/lib/asagiri/volumes/spt/_data\t/app/sub/cfg\tcreate,ro\tsubpath=sub/cfg",
                "/v/app\t/app\tcreate,copyup",
                "tmpfs\t/tmp\ttmpfs,noexec,ro",
                "tmpfs\t/run\ttmpfs,ro,rw",
            ],
        );
        let Msg::Copy(spec) = asagiri_proto::decode(&buf).unwrap() else { panic!() };
        let got = parse_mount_access(spec.mounts).unwrap();
        assert_eq!(
            got,
            [
                MountAccess { target: PathBuf::from("/app"), ro: false, tmpfs: false },
                MountAccess { target: PathBuf::from("/tmp"), ro: true, tmpfs: true },
                MountAccess { target: PathBuf::from("/run"), ro: false, tmpfs: true },
                MountAccess { target: PathBuf::from("/app/sub"), ro: true, tmpfs: false },
                MountAccess { target: PathBuf::from("/app/sub/cfg"), ro: true, tmpfs: false },
            ]
        );
        for bad_line in [
            "/src\t../escape\tro",
            "/host/dir\t/x\tro\tsubpath=sub",
            "tmpfs\t/x\ttmpfs\tsubpath=sub",
            "/var/lib/asagiri/volumes/v/_data\t/x\tcreate\tsubpath=../escape",
        ] {
            let mut bad = Vec::new();
            asagiri_proto::encode_copy(&mut bad, copy_op::IN, "c1", "/", 0, &[], "", &[bad_line]);
            let Msg::Copy(bad_spec) = asagiri_proto::decode(&bad).unwrap() else { panic!() };
            assert!(parse_mount_access(bad_spec.mounts).is_err(), "{bad_line:?}");
        }
    }

    #[test]
    fn check_writable_enforces_innermost_mount_and_readonly_rootfs() {
        let m = |target: &str, ro: bool| MountAccess { target: PathBuf::from(target), ro, tmpfs: false };
        let mounts = [m("/app", false), m("/app/ro", true), m("/app/ro/rw", false), m("/ro", true)];
        let err = |p: &str, ro_root: bool| check_writable(Path::new(p), &mounts, ro_root).unwrap_err().to_string();

        assert_eq!(err("/ro", false), "forbidden: mounted volume is marked read-only");
        assert_eq!(err("/ro/sub/f", false), "forbidden: mounted volume is marked read-only");
        assert_eq!(err("/app/ro", false), "forbidden: mounted volume is marked read-only");
        assert_eq!(err("/app/ro/file", false), "forbidden: mounted volume is marked read-only");
        // Component boundary: `/app/ro2` is under `/app` (rw), not `/app/ro`.
        assert!(check_writable(Path::new("/app/ro2/file"), &mounts, true).is_ok());
        // Writable nested mount inside a read-only mount succeeds.
        assert!(check_writable(Path::new("/app/ro/rw"), &mounts, true).is_ok());
        assert!(check_writable(Path::new("/app/ro/rw/x"), &mounts, true).is_ok());
        // Path outside every mount: refused iff `--read-only`.
        assert!(check_writable(Path::new("/etc"), &mounts, false).is_ok());
        assert_eq!(err("/etc", true), "forbidden: container rootfs is marked read-only");
        // Writable mount on a `--read-only` rootfs succeeds.
        assert!(check_writable(Path::new("/app/file"), &mounts, true).is_ok());
        // `:ro` mount on a `--read-only` rootfs reports the mounted volume error.
        assert_eq!(err("/ro/x", true), "forbidden: mounted volume is marked read-only");
    }

    #[test]
    fn unpack_in_refuses_ro_mounts_and_overwrites_file_mounts_in_place() {
        let base = std::env::temp_dir().join(format!("asagiri-copy-ro-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("root");
        fs::create_dir_all(root.join("ro")).unwrap();
        fs::create_dir_all(root.join("rw")).unwrap();
        fs::create_dir_all(root.join("etc")).unwrap();
        fs::write(root.join("etc/app.conf"), b"old").unwrap();
        fs::write(root.join("etc/ro.conf"), b"stay").unwrap();
        std::os::unix::fs::symlink(root.join("etc"), root.join("rw/to_etc")).unwrap();
        let canonical_root = fs::canonicalize(&root).unwrap();
        let mounts = [
            MountAccess { target: canonical_root.join("ro"), ro: true, tmpfs: false },
            MountAccess { target: canonical_root.join("rw"), ro: false, tmpfs: false },
            MountAccess { target: canonical_root.join("etc/app.conf"), ro: false, tmpfs: false },
            MountAccess { target: canonical_root.join("etc/ro.conf"), ro: true, tmpfs: false },
        ];
        let tar_file = |name: &str, data: &[u8]| {
            let mut b = tar::Builder::new(Vec::new());
            let mut h = tar::Header::new_gnu();
            h.set_entry_type(tar::EntryType::Regular);
            h.set_size(data.len() as u64);
            h.set_mode(0o640);
            h.set_mtime(0);
            h.set_cksum();
            b.append_data(&mut h, name, data).unwrap();
            b.into_inner().unwrap()
        };

        // Entry targeting a `:ro` file bind mount is refused before writing.
        let bytes = tar_file("ro.conf", b"pwn");
        let err = unpack_in(&bytes[..], &canonical_root.join("etc"), &canonical_root.join("etc"), 0, None, &mounts, false).unwrap_err();
        assert_eq!(err.to_string(), "forbidden: mounted volume is marked read-only");
        assert_eq!(fs::read(canonical_root.join("etc/ro.conf")).unwrap(), b"stay");

        // Entry escaping a `:rw` volume through a symlink to a `--read-only` rootfs is refused.
        let bytes = tar_file("to_etc/pwn", b"bad");
        let err = unpack_in(&bytes[..], &canonical_root.join("rw"), &canonical_root.join("rw"), 0, None, &mounts, true).unwrap_err();
        assert_eq!(err.to_string(), "forbidden: container rootfs is marked read-only");
        assert!(!canonical_root.join("etc/pwn").exists());

        // Entry targeting a `:rw` file bind mount overwrites in place (keeping inode and zero mtime).
        let before_ino = fs::symlink_metadata(canonical_root.join("etc/app.conf")).unwrap().ino();
        let bytes = tar_file("app.conf", b"updated");
        unpack_in(&bytes[..], &canonical_root.join("etc"), &canonical_root.join("etc"), 0, None, &mounts, false).unwrap();
        let after = fs::symlink_metadata(canonical_root.join("etc/app.conf")).unwrap();
        assert_eq!(after.ino(), before_ino, "file bind mount must be overwritten in place, not unlinked");
        assert_eq!(fs::read(canonical_root.join("etc/app.conf")).unwrap(), b"updated");
        assert_eq!(after.mtime(), 0);
        assert_eq!(after.mode() & 0o777, 0o640);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn paced_writer_waits_for_credit_and_bounds_chunks_to_64kib() {
        use std::os::unix::net::UnixStream;
        let (mut host, guest) = UnixStream::pair().unwrap();
        let data = vec![0x5a_u8; PACED_CHUNK + 1234];
        let expected = data.clone();
        let t = std::thread::spawn(move || {
            let mut w = PacedWriter::new(guest);
            w.write_all(&data).unwrap();
            w.finish().unwrap();
        });

        let mut received = Vec::new();
        let mut sizes = Vec::new();
        loop {
            host.write_all(&[1]).unwrap();
            let mut hdr = [0u8; 4];
            host.read_exact(&mut hdr).unwrap();
            let len = u32::from_le_bytes(hdr) as usize;
            if len == 0 {
                break;
            }
            assert!(len <= PACED_CHUNK, "chunk {len} exceeded {PACED_CHUNK}");
            sizes.push(len);
            let mut chunk = vec![0u8; len];
            host.read_exact(&mut chunk).unwrap();
            received.extend_from_slice(&chunk);
        }
        t.join().unwrap();
        assert_eq!(sizes, vec![PACED_CHUNK, 1234]);
        assert_eq!(received, expected);
    }

    #[test]
    fn pack_layer_preserves_subsecond_pax_mtime_and_lexicographical_order() {
        let dir = std::env::temp_dir().join(format!("asagiri-pack-subsec-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("z-dir")).unwrap();
        fs::write(dir.join("z-dir/file"), b"nested").unwrap();
        fs::write(dir.join("a-file"), b"top").unwrap();

        let set_time = |p: &Path, sec: i64, nsec: i64| {
            let c = sys::cstr(p).unwrap();
            let t = [libc::timespec { tv_sec: sec, tv_nsec: nsec }, libc::timespec { tv_sec: sec, tv_nsec: nsec }];
            // SAFETY: valid NUL-terminated path and two timespec structs.
            sys::check(unsafe { libc::utimensat(libc::AT_FDCWD, c.as_ptr(), t.as_ptr(), libc::AT_SYMLINK_NOFOLLOW) } as _, "utimensat").unwrap();
        };
        set_time(&dir.join("a-file"), -1, 750_000_000);
        set_time(&dir.join("z-dir/file"), 1_700_000_005, 987_654_321);

        let mut tar1 = Vec::new();
        pack_layer_dir(&dir, &mut tar1).unwrap();
        let mut tar2 = Vec::new();
        pack_layer_dir(&dir, &mut tar2).unwrap();
        assert_eq!(tar1, tar2, "pack_layer_dir output must be deterministic");

        let mut archive = tar::Archive::new(tar1.as_slice());
        let mut seen = Vec::new();
        let mut mtimes = std::collections::HashMap::new();
        for res in archive.entries().unwrap() {
            let mut entry = res.unwrap();
            let name = String::from_utf8(entry.path_bytes().into_owned()).unwrap();
            if let Some(pax) = entry.pax_extensions().unwrap() {
                for ext in pax {
                    let ext = ext.unwrap();
                    if ext.key() == Ok("mtime") {
                        mtimes.insert(name.clone(), String::from_utf8(ext.value_bytes().to_vec()).unwrap());
                    }
                }
            }
            seen.push(name);
        }
        assert_eq!(seen, vec!["a-file", "z-dir/", "z-dir/file"]);
        assert_eq!(mtimes.get("a-file").map(String::as_str), Some("-0.25"));
        assert_eq!(mtimes.get("z-dir/file").map(String::as_str), Some("1700000005.987654321"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pack_layer_round_trip_untar_in_to_pack_layer_job_to_untar_in() {
        // SAFETY: plain getter.
        if unsafe { libc::geteuid() } != 0 {
            eprintln!("skipped: needs root for chroot, devices, owners, and trusted/security xattrs");
            return;
        }
        use sha2::{Digest, Sha256};
        use std::os::unix::net::UnixStream;

        let base = std::env::temp_dir().join(format!("asagiri-pack-roundtrip-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let layers_root = base.join("layers");
        let repacked_root = base.join("repacked");
        fs::create_dir_all(&layers_root).unwrap();
        fs::create_dir_all(&repacked_root).unwrap();

        let hex = "a".repeat(64);
        let digest = format!("sha256:{hex}");
        let diff_id = format!("sha256:{}", "b".repeat(64));
        let paths = Paths {
            layers: layers_root.clone(),
            containers: base.join("containers"),
            cgroup: base.join("cgroup"),
            cgroup_root: base.clone(),
            run_dir: base.join("run"),
            record_extra_cgroups: false,
        };

        // Build rich input OCI layer tar using `asagiri_proto::layertar`.
        // VFS_CAP_REVISION_2 (20 bytes) with CAP_NET_BIND_SERVICE permitted + effective.
        let cap: &[u8] = &[1, 0, 0, 2, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let bin_xattr: &[u8] = b"line1\nline2\0end";
        let input_tar = {
            let mut out = Vec::new();
            let mut emit = |e: Entry<'_>, body: &[u8]| {
                layertar::header(&mut out, &e);
                if !body.is_empty() {
                    out.extend_from_slice(body);
                    out.resize(out.len() + layertar::padding(body.len() as u64), 0);
                }
            };
            let dir_entry = |name: &'static [u8], mode: u32| Entry {
                name,
                kind: Kind::Dir,
                link: b"",
                mode,
                uid: 0,
                gid: 0,
                size: 0,
                mtime: 1_700_000_010,
                devmajor: 0,
                devminor: 0,
                records: &[],
            };
            for d in [
                &b"deep/"[..],
                b"deep/l1/",
                b"deep/l1/l2/",
                b"deep/l1/l2/l3/",
                b"deep/l1/l2/l3/l4/",
                b"deep/l1/l2/l3/l4/bin/",
                b"dev/",
                b"etc/",
                b"hl/",
                b"hl/sub/",
                b"ipc/",
                b"opaque/",
                b"sgid-dir/",
                b"sym/",
            ] {
                let mode = if d == b"sgid-dir/" { 0o2755 } else { 0o755 };
                emit(dir_entry(d, mode), b"");
            }
            let suid_recs = [
                ("SCHILY.xattr.security.capability", cap),
                ("SCHILY.xattr.user.note", bin_xattr),
            ];
            emit(
                Entry {
                    name: b"deep/l1/l2/l3/l4/bin/suid-tool",
                    kind: Kind::File,
                    link: b"",
                    mode: 0o4755,
                    uid: 1000,
                    gid: 2000,
                    size: 11,
                    mtime: 1_700_000_020,
                    devmajor: 0,
                    devminor: 0,
                    records: &suid_recs,
                },
                b"suid-binary",
            );
            emit(
                Entry {
                    name: b"dev/blk",
                    kind: Kind::Block,
                    link: b"",
                    mode: 0o660,
                    uid: 0,
                    gid: 6,
                    size: 0,
                    mtime: 1_700_000_025,
                    devmajor: 8,
                    devminor: 0,
                    records: &[],
                },
                b"",
            );
            emit(
                Entry {
                    name: b"dev/nullish",
                    kind: Kind::Char,
                    link: b"",
                    mode: 0o666,
                    uid: 0,
                    gid: 0,
                    size: 0,
                    mtime: 1_700_000_026,
                    devmajor: 1,
                    devminor: 3,
                    records: &[],
                },
                b"",
            );
            emit(Entry::whiteout(b"etc/.wh.gone"), b"");
            let hl_recs = [("SCHILY.xattr.user.hl", &b"one"[..])];
            emit(
                Entry {
                    name: b"hl/a",
                    kind: Kind::File,
                    link: b"",
                    mode: 0o640,
                    uid: 123,
                    gid: 456,
                    size: 17,
                    mtime: 1_700_000_030,
                    devmajor: 0,
                    devminor: 0,
                    records: &hl_recs,
                },
                b"shared-inode-data",
            );
            emit(
                Entry {
                    name: b"hl/b",
                    kind: Kind::HardLink,
                    link: b"hl/a",
                    mode: 0o640,
                    uid: 123,
                    gid: 456,
                    size: 0,
                    mtime: 1_700_000_030,
                    devmajor: 0,
                    devminor: 0,
                    records: &[],
                },
                b"",
            );
            emit(
                Entry {
                    name: b"hl/sub/c",
                    kind: Kind::HardLink,
                    link: b"hl/a",
                    mode: 0o640,
                    uid: 123,
                    gid: 456,
                    size: 0,
                    mtime: 1_700_000_030,
                    devmajor: 0,
                    devminor: 0,
                    records: &[],
                },
                b"",
            );
            emit(
                Entry {
                    name: b"ipc/pipe",
                    kind: Kind::Fifo,
                    link: b"",
                    mode: 0o600,
                    uid: 42,
                    gid: 43,
                    size: 0,
                    mtime: 1_700_000_040,
                    devmajor: 0,
                    devminor: 0,
                    records: &[],
                },
                b"",
            );
            emit(Entry::whiteout(b"opaque/.wh..wh..opq"), b"");
            emit(
                Entry {
                    name: b"opaque/kept",
                    kind: Kind::File,
                    link: b"",
                    mode: 0o644,
                    uid: 0,
                    gid: 0,
                    size: 4,
                    mtime: 1_700_000_045,
                    devmajor: 0,
                    devminor: 0,
                    records: &[],
                },
                b"kept",
            );
            emit(
                Entry {
                    name: b"sgid-dir/sgid-bin",
                    kind: Kind::File,
                    link: b"",
                    mode: 0o2755,
                    uid: 0,
                    gid: 500,
                    size: 4,
                    mtime: 1_700_000_050,
                    devmajor: 0,
                    devminor: 0,
                    records: &[],
                },
                b"sgid",
            );
            emit(
                Entry {
                    name: b"sym/dangling",
                    kind: Kind::Symlink,
                    link: b"/nonexistent/../escape",
                    mode: 0o777,
                    uid: 0,
                    gid: 0,
                    size: 0,
                    mtime: 1_700_000_055,
                    devmajor: 0,
                    devminor: 0,
                    records: &[],
                },
                b"",
            );
            emit(
                Entry {
                    name: b"sym/rel",
                    kind: Kind::Symlink,
                    link: b"../hl/a",
                    mode: 0o777,
                    uid: 0,
                    gid: 0,
                    size: 0,
                    mtime: 1_700_000_060,
                    devmajor: 0,
                    devminor: 0,
                    records: &[],
                },
                b"",
            );
            out.extend_from_slice(&layertar::END);
            out
        };

        let layer_dir = layers_root.join(&hex);
        fs::create_dir_all(&layer_dir).unwrap();
        super::super::layers::untar_in(&input_tar[..], &layer_dir, || false).unwrap();

        // Plant overlayfs-internal `trusted.*` xattrs that must be stripped when packing.
        let c_opaque_kept = sys::cstr(layer_dir.join("opaque/kept")).unwrap();
        // SAFETY: valid NUL-terminated path and xattr strings.
        sys::check(
            unsafe { libc::lsetxattr(c_opaque_kept.as_ptr(), c"trusted.overlay.redirect".as_ptr(), b"/outside".as_ptr().cast(), 8, 0) } as _,
            "set trusted.overlay.redirect",
        )
        .unwrap();
        sys::check(
            unsafe { libc::lsetxattr(c_opaque_kept.as_ptr(), c"trusted.overlay.metacopy".as_ptr(), b"".as_ptr().cast(), 0, 0) } as _,
            "set trusted.overlay.metacopy",
        )
        .unwrap();

        let run_pack_job = |id: &str| -> Result<Vec<u8>, String> {
            let (mut host_sock, guest_sock) = UnixStream::pair().unwrap();
            let mut guest_file = fs::File::from(std::os::fd::OwnedFd::from(guest_sock));
            let id_owned = id.to_owned();
            let paths_clone = Paths {
                layers: paths.layers.clone(),
                containers: paths.containers.clone(),
                cgroup: paths.cgroup.clone(),
                cgroup_root: paths.cgroup_root.clone(),
                run_dir: paths.run_dir.clone(),
                record_extra_cgroups: paths.record_extra_cgroups,
            };
            let handle = std::thread::spawn(move || {
                // Isolate this thread's `/` and cwd so `chroot` in `pack_layer_job` does not affect the test process.
                // SAFETY: `unshare(CLONE_FS)` detaches only this thread's fs struct.
                sys::check(unsafe { libc::unshare(libc::CLONE_FS) } as _, "unshare CLONE_FS").unwrap();
                let mut req = Vec::new();
                asagiri_proto::encode_copy::<&str>(&mut req, copy_op::PACK_LAYER, &id_owned, "", copy_flags::CHUNKED, &[], "", &[]);
                let Msg::Copy(spec) = asagiri_proto::decode(&req).unwrap() else { panic!() };
                if let Err(e) = pack_layer_job(&mut guest_file, &spec, &paths_clone) {
                    let _ = reply_error(&mut guest_file, &asagiri_proto::fmt_err_chain(&e));
                }
            });

            let mut frame = Vec::new();
            read_frame(&mut host_sock, &mut frame).unwrap();
            match asagiri_proto::decode(&frame).unwrap() {
                Msg::CopyDone => {}
                Msg::Error(e) => {
                    handle.join().unwrap();
                    return Err(e.to_owned());
                }
                other => panic!("unexpected start frame: {other:?}"),
            }
            let mut tar_bytes = Vec::new();
            Chunks::new(&mut host_sock).read_to_end(&mut tar_bytes).unwrap();
            read_frame(&mut host_sock, &mut frame).unwrap();
            match asagiri_proto::decode(&frame).unwrap() {
                Msg::CopyDone => {
                    handle.join().unwrap();
                    Ok(tar_bytes)
                }
                Msg::Error(e) => {
                    handle.join().unwrap();
                    Err(e.to_owned())
                }
                other => panic!("unexpected end frame: {other:?}"),
            }
        };

        // 1. Layer with `.staging` only (no `.done`) must be refused.
        fs::write(layers_root.join(format!("{hex}.staging")), diff_id.as_bytes()).unwrap();
        let err = run_pack_job(&digest).unwrap_err();
        assert!(err.contains("is not unpacked"), "unexpected error: {err}");
        let err_bad = run_pack_job("not-a-digest").unwrap_err();
        assert!(err_bad.contains("bad layer digest"), "unexpected error: {err_bad}");

        // 2. Commit `.done` marker and stream packed OCI tar twice to check determinism.
        fs::write(layers_root.join(format!("{hex}.done")), diff_id.as_bytes()).unwrap();
        let packed1 = run_pack_job(&digest).unwrap();
        let packed2 = run_pack_job(&hex).unwrap();
        assert_eq!(Sha256::digest(&packed1), Sha256::digest(&packed2), "packed layer stream must be deterministic");

        // Verify no `trusted.*` PAX records exist in the stream and entries follow depth-first order.
        let mut entry_names = Vec::new();
        {
            let raw_pax: super::super::tarnum::RawPaxSlot = std::rc::Rc::new(std::cell::RefCell::new(None));
            let mut archive = tar::Archive::new(super::super::tarnum::GoNumbers::with_pax(
                packed1.as_slice(),
                std::rc::Rc::clone(&raw_pax),
            ));
            for entry in archive.entries().unwrap() {
                let entry = entry.unwrap();
                let pax_bytes = raw_pax.borrow_mut().take();
                entry_names.push(String::from_utf8(entry.path_bytes().into_owned()).unwrap());
                if let Some(raw) = pax_bytes {
                    let xattrs = super::super::tarnum::pax_xattrs(&raw, |_| true).unwrap();
                    assert!(
                        !xattrs.iter().any(|(k, _)| k.as_bytes().starts_with(b"trusted.")),
                        "trusted xattr leaked in PAX stream: {xattrs:?}"
                    );
                }
            }
        }
        assert!(entry_names.contains(&"etc/.wh.gone".to_owned()), "{entry_names:?}");
        assert!(entry_names.contains(&"opaque/.wh..wh..opq".to_owned()), "{entry_names:?}");

        // 3. Unpack `packed1` into `repacked_root` and verify full fidelity.
        super::super::layers::untar_in(&packed1[..], &repacked_root, || false).unwrap();

        let meta = |rel: &str| fs::symlink_metadata(repacked_root.join(rel)).unwrap();
        let get_xattr = |rel: &str, attr: &std::ffi::CStr| -> Option<Vec<u8>> {
            let c = sys::cstr(repacked_root.join(rel)).unwrap();
            let mut v = vec![0u8; 256];
            // SAFETY: valid path and xattr name.
            let n = unsafe { libc::lgetxattr(c.as_ptr(), attr.as_ptr(), v.as_mut_ptr().cast(), v.len()) };
            (n >= 0).then(|| v[..n as usize].to_vec())
        };

        let suid = meta("deep/l1/l2/l3/l4/bin/suid-tool");
        assert_eq!((suid.uid(), suid.gid(), suid.mode() & 0o7777), (1000, 2000, 0o4755));
        assert_eq!(fs::read(repacked_root.join("deep/l1/l2/l3/l4/bin/suid-tool")).unwrap(), b"suid-binary");
        assert_eq!(get_xattr("deep/l1/l2/l3/l4/bin/suid-tool", c"user.note").as_deref(), Some(bin_xattr));
        assert_eq!(get_xattr("deep/l1/l2/l3/l4/bin/suid-tool", c"security.capability").as_deref(), Some(cap));

        assert_eq!(meta("sgid-dir").mode() & 0o7777, 0o2755);
        let sgid = meta("sgid-dir/sgid-bin");
        assert_eq!((sgid.uid(), sgid.gid(), sgid.mode() & 0o7777), (0, 500, 0o2755));
        assert_eq!(fs::read(repacked_root.join("sgid-dir/sgid-bin")).unwrap(), b"sgid");

        let (ha, hb, hc) = (meta("hl/a"), meta("hl/b"), meta("hl/sub/c"));
        assert_eq!((ha.dev(), ha.ino(), ha.nlink()), (hb.dev(), hb.ino(), 3));
        assert_eq!((ha.dev(), ha.ino(), hc.nlink()), (hc.dev(), hc.ino(), 3));
        assert_eq!((ha.uid(), ha.gid(), ha.mode() & 0o7777), (123, 456, 0o640));
        assert_eq!(fs::read(repacked_root.join("hl/sub/c")).unwrap(), b"shared-inode-data");
        assert_eq!(get_xattr("hl/a", c"user.hl").as_deref(), Some(&b"one"[..]));

        assert!(meta("sym/rel").file_type().is_symlink());
        assert_eq!(fs::read_link(repacked_root.join("sym/rel")).unwrap(), Path::new("../hl/a"));
        assert!(meta("sym/dangling").file_type().is_symlink());
        assert_eq!(fs::read_link(repacked_root.join("sym/dangling")).unwrap(), Path::new("/nonexistent/../escape"));

        let fifo = meta("ipc/pipe");
        assert!(fifo.file_type().is_fifo());
        assert_eq!((fifo.uid(), fifo.gid(), fifo.mode() & 0o7777), (42, 43, 0o600));

        let chr = meta("dev/nullish");
        assert!(chr.file_type().is_char_device());
        assert_eq!((libc::major(chr.rdev()), libc::minor(chr.rdev()), chr.mode() & 0o7777), (1, 3, 0o666));

        let blk = meta("dev/blk");
        assert!(blk.file_type().is_block_device());
        assert_eq!((libc::major(blk.rdev()), libc::minor(blk.rdev()), blk.uid(), blk.gid(), blk.mode() & 0o7777), (8, 0, 0, 6, 0o660));

        assert!(is_whiteout(&meta("etc/gone")));
        assert!(!repacked_root.join("etc/.wh.gone").exists());

        assert!(is_opaque(&repacked_root.join("opaque")));
        assert!(!repacked_root.join("opaque/.wh..wh..opq").exists());
        assert_eq!(fs::read(repacked_root.join("opaque/kept")).unwrap(), b"kept");
        assert_eq!(get_xattr("opaque/kept", c"trusted.overlay.redirect"), None);
        assert_eq!(get_xattr("opaque/kept", c"trusted.overlay.metacopy"), None);

        let _ = fs::remove_dir_all(&base);
    }
}
