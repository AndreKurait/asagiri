//! Preflight update members using macOS libarchive, the parser behind bsdtar.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path};
use std::ptr::{NonNull, null_mut};

#[link(name = "archive")]
unsafe extern "C" {
    fn archive_read_new() -> *mut c_void;
    fn archive_read_support_filter_gzip(reader: *mut c_void) -> c_int;
    fn archive_read_support_format_tar(reader: *mut c_void) -> c_int;
    fn archive_read_open_filename(
        reader: *mut c_void,
        path: *const c_char,
        block_size: usize,
    ) -> c_int;
    fn archive_read_next_header(reader: *mut c_void, entry: *mut *mut c_void) -> c_int;
    fn archive_read_free(reader: *mut c_void) -> c_int;
    fn archive_error_string(reader: *mut c_void) -> *const c_char;
    fn archive_entry_pathname(entry: *mut c_void) -> *const c_char;
    fn archive_entry_hardlink(entry: *mut c_void) -> *const c_char;
    fn archive_entry_symlink(entry: *mut c_void) -> *const c_char;
    fn archive_entry_filetype(entry: *mut c_void) -> libc::mode_t;
}

struct Reader(NonNull<c_void>);

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: This reader owns the allocation from archive_read_new.
        unsafe { archive_read_free(self.0.as_ptr()) };
    }
}

fn invalid(reason: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("invalid update archive: {reason}"),
    )
}

impl Reader {
    fn check(&self, status: c_int) -> io::Result<()> {
        if status == 0 {
            return Ok(());
        }
        // SAFETY: The error string belongs to the live reader. Copy it before
        // the next libarchive call can invalidate it.
        let detail = unsafe {
            let ptr = archive_error_string(self.0.as_ptr());
            (!ptr.is_null()).then(|| CStr::from_ptr(ptr).to_string_lossy().into_owned())
        };
        Err(invalid(
            detail.unwrap_or_else(|| format!("libarchive status {status}")),
        ))
    }
}

fn relative_components(path: &Path) -> Option<impl Iterator<Item = Component<'_>>> {
    let parts = path.components().filter(|part| *part != Component::CurDir);
    (!path.as_os_str().is_empty()
        && parts
            .clone()
            .all(|part| matches!(part, Component::Normal(_))))
    .then_some(parts)
}

// Adapted from the preflight proposed in Kiri PR #419 (01b9860344d05ffa54a80655a6137d48670c8d84).
// libarchive supplies effective names after handling tar extension records.
pub(super) fn check(path: &Path) -> io::Result<()> {
    let path = CString::new(path.as_os_str().as_bytes()).map_err(invalid)?;
    // SAFETY: The reader is owned until this function returns. A successful
    // next_header borrows an entry from it until the next reader operation.
    unsafe {
        let reader = Reader(
            NonNull::new(archive_read_new())
                .ok_or_else(|| io::Error::other("could not allocate archive reader"))?,
        );
        let raw = reader.0.as_ptr();
        reader.check(archive_read_support_filter_gzip(raw))?;
        reader.check(archive_read_support_format_tar(raw))?;
        reader.check(archive_read_open_filename(raw, path.as_ptr(), 64 * 1024))?;
        let mut found_bundle = false;
        loop {
            let mut entry = null_mut();
            let status = archive_read_next_header(raw, &mut entry);
            if status == 1 {
                // ARCHIVE_EOF
                break;
            }
            reader.check(status)?;
            let name = archive_entry_pathname(entry);
            if name.is_null() {
                return Err(invalid("member has no name"));
            }
            let name = Path::new(std::ffi::OsStr::from_bytes(CStr::from_ptr(name).to_bytes()));
            let kind = archive_entry_filetype(entry);
            let hardlink = archive_entry_hardlink(entry);
            let symlink = archive_entry_symlink(entry);
            let mut parts = relative_components(name).ok_or_else(|| invalid(name.display()))?;
            let root = parts.next().map(|part| part.as_os_str());
            let at_root = parts.next().is_none();
            if root == Some("._Asagiri.app".as_ref())
                && at_root
                && kind == libc::S_IFREG
                && hardlink.is_null()
                && symlink.is_null()
            {
                continue;
            }
            if root != Some("Asagiri.app".as_ref()) {
                return Err(invalid(format_args!(
                    "member outside Asagiri.app: {}",
                    name.display()
                )));
            }
            if at_root {
                if kind != libc::S_IFDIR || !hardlink.is_null() || !symlink.is_null() {
                    return Err(invalid("Asagiri.app must be a directory"));
                }
                found_bundle = true;
            } else if !hardlink.is_null() {
                let target = Path::new(std::ffi::OsStr::from_bytes(
                    CStr::from_ptr(hardlink).to_bytes(),
                ));
                let mut parts =
                    relative_components(target).ok_or_else(|| invalid(name.display()))?;
                if parts.next().map(|part| part.as_os_str()) != Some("Asagiri.app".as_ref())
                    || parts.next().is_none()
                {
                    return Err(invalid(format_args!(
                        "hardlink outside the bundle: {}",
                        name.display()
                    )));
                }
            } else if !symlink.is_null() {
                let target = Path::new(std::ffi::OsStr::from_bytes(
                    CStr::from_ptr(symlink).to_bytes(),
                ));
                // Framework links can point down and across within the same directory.
                // Parent components can resolve differently through another symlink.
                if relative_components(target).is_none() {
                    return Err(invalid(format_args!(
                        "unsupported symlink target at {}",
                        name.display()
                    )));
                }
            } else if !matches!(kind, libc::S_IFREG | libc::S_IFDIR) {
                return Err(invalid(format_args!(
                    "unsupported member type at {}",
                    name.display()
                )));
            }
        }
        if !found_bundle {
            return Err(invalid("missing Asagiri.app directory"));
        }
    }
    Ok(())
}

// Ported from the tests of Kiri PR 419 (https://github.com/libracoder/kiri/pull/419, 01b98603),
// renamed for Asagiri and run against this preflight, plus the cases where its
// rules differ from that proposal.
#[cfg(test)]
mod tests {
    use super::check;
    use std::io::{self, Write};

    fn update_entry(kind: tar::EntryType) -> tar::Header {
        let mut h = tar::Header::new_gnu();
        h.set_size(0);
        h.set_mode(0o644);
        h.set_uid(0);
        h.set_gid(0);
        h.set_mtime(0);
        h.set_entry_type(kind);
        h
    }

    fn gzip(tar: Vec<u8>) -> Vec<u8> {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(&tar).unwrap();
        gz.finish().unwrap()
    }

    /// An archive as a release makes it: the app, its binary and a framework
    /// link, plus whatever `extra` adds after them.
    fn update_tar(extra: impl FnOnce(&mut tar::Builder<Vec<u8>>)) -> Vec<u8> {
        update_tar_after(|_| {}, extra)
    }

    /// The same, with `before` written ahead of the bundle, where bsdtar puts
    /// an AppleDouble `._Asagiri.app`: libarchive reads a `._` member as the
    /// metadata of the member after it, so one at the end reads as truncated.
    fn update_tar_after(before: impl FnOnce(&mut tar::Builder<Vec<u8>>), extra: impl FnOnce(&mut tar::Builder<Vec<u8>>)) -> Vec<u8> {
        let mut b = tar::Builder::new(Vec::new());
        before(&mut b);
        b.append_data(&mut update_entry(tar::EntryType::Directory), "Asagiri.app/", &[][..]).unwrap();
        let mut file = update_entry(tar::EntryType::Regular);
        file.set_size(6);
        b.append_data(&mut file, "Asagiri.app/Contents/MacOS/asagiri", &b"binary"[..]).unwrap();
        b.append_link(&mut update_entry(tar::EntryType::Symlink), "Asagiri.app/Contents/Frameworks/F.framework/Versions/Current", "A").unwrap();
        extra(&mut b);
        gzip(b.into_inner().unwrap())
    }

    /// An archive of only the entries `add` writes, with no bundle around them.
    fn bare_tar(add: impl FnOnce(&mut tar::Builder<Vec<u8>>)) -> Vec<u8> {
        let mut b = tar::Builder::new(Vec::new());
        add(&mut b);
        gzip(b.into_inner().unwrap())
    }

    /// `check` on `bytes`, with the file it reads cleaned up.
    fn check_bytes(bytes: &[u8]) -> io::Result<()> {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("asagiri-update-check-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Asagiri.tar.gz");
        std::fs::write(&path, bytes).unwrap();
        let result = check(&path);
        std::fs::remove_dir_all(&dir).unwrap();
        result
    }

    fn refused(bytes: &[u8], what: &str) -> String {
        let err = check_bytes(bytes).expect_err(what);
        assert_eq!(err.kind(), io::ErrorKind::InvalidData, "{what}: {err}");
        err.to_string()
    }

    /// A header whose name is `name` as the tar bytes carry it, `..` and a
    /// leading `/` included: the builder's own setters refuse both.
    fn named(name: &str, kind: tar::EntryType) -> tar::Header {
        let mut h = update_entry(kind);
        h.set_size(1);
        let b = h.as_mut_bytes();
        b[..100].fill(0);
        b[..name.len()].copy_from_slice(name.as_bytes());
        h.set_cksum();
        h
    }

    fn one_byte(b: &mut tar::Builder<Vec<u8>>, name: &str) {
        let mut h = update_entry(tar::EntryType::Regular);
        h.set_size(1);
        b.append_data(&mut h, name, &b"x"[..]).unwrap();
    }

    #[test]
    fn a_well_formed_update_archive_passes() {
        check_bytes(&update_tar(|_| {})).unwrap();
        // macOS's AppleDouble file for the bundle comes first, beside it.
        check_bytes(&update_tar_after(|b| one_byte(b, "._Asagiri.app"), |_| {})).unwrap();
    }

    /// Names that climb out of the stage, or sit beside the app, are refused
    /// before /usr/bin/tar writes anything.
    #[test]
    fn archive_names_must_stay_under_the_app() {
        let entry = |b: &mut tar::Builder<Vec<u8>>, name: &str| b.append(&named(name, tar::EntryType::Regular), &b"x"[..]).unwrap();
        for (name, why) in [
            ("../evil", "invalid update archive: ../evil"),
            ("Asagiri.app/../../evil", "invalid update archive: Asagiri.app/../../evil"),
            ("/tmp/evil", "invalid update archive: /tmp/evil"),
            ("Other/x", "member outside Asagiri.app: Other/x"),
            ("./evil", "member outside Asagiri.app: ./evil"),
            // Only a top-level regular AppleDouble file may sit beside it.
            ("._Asagiri.app/x", "member outside Asagiri.app: ._Asagiri.app/x"),
        ] {
            let err = refused(&update_tar(|b| entry(b, name)), name);
            assert!(err.contains(why), "{name}: {err}");
        }
    }

    #[test]
    fn links_must_stay_inside_the_bundle() {
        fn link_tar(kind: tar::EntryType, target: &str) -> Vec<u8> {
            update_tar(|b| b.append_link(&mut update_entry(kind), "Asagiri.app/Contents/link", target).unwrap())
        }
        // Unlike the Kiri proposal, which allowed a `..` that stays inside the
        // bundle, any `..` in a symlink target is refused on purpose: a parent
        // component can resolve differently through another symlink.
        for target in ["../../evil", "/tmp/evil", "../../../..", "../MacOS/asagiri"] {
            let err = refused(&link_tar(tar::EntryType::Symlink, target), &format!("symlink -> {target}"));
            assert!(err.contains("unsupported symlink target at Asagiri.app/Contents/link"), "{target}: {err}");
        }
        check_bytes(&link_tar(tar::EntryType::Symlink, "MacOS/asagiri")).unwrap();
        // A hard link names another entry from the archive root.
        for (target, why) in [
            ("../../evil", "invalid update archive: Asagiri.app/Contents/link"),
            ("/tmp/evil", "invalid update archive: Asagiri.app/Contents/link"),
            ("Other/x", "hardlink outside the bundle: Asagiri.app/Contents/link"),
            ("Asagiri.app", "hardlink outside the bundle: Asagiri.app/Contents/link"),
        ] {
            let err = refused(&link_tar(tar::EntryType::Link, target), &format!("hardlink -> {target}"));
            assert!(err.contains(why), "{target}: {err}");
        }
        check_bytes(&link_tar(tar::EntryType::Link, "Asagiri.app/Contents/MacOS/asagiri")).unwrap();
    }

    #[test]
    fn special_files_and_a_missing_app_are_refused() {
        let fifo = update_tar(|b| b.append_data(&mut update_entry(tar::EntryType::Fifo), "Asagiri.app/pipe", &[][..]).unwrap());
        let err = refused(&fifo, "fifo");
        assert!(err.contains("unsupported member type at Asagiri.app/pipe"), "{err}");
        let stray = bare_tar(|b| one_byte(b, "x"));
        let err = refused(&stray, "no app, stray file");
        assert!(err.contains("member outside Asagiri.app: x"), "{err}");
        let empty = bare_tar(|_| {});
        let err = refused(&empty, "empty archive");
        assert!(err.contains("missing Asagiri.app directory"), "{err}");
        // Members under Asagiri.app/ without the directory entry itself.
        let no_root = bare_tar(|b| one_byte(b, "Asagiri.app/Contents/x"));
        let err = refused(&no_root, "no root entry");
        assert!(err.contains("missing Asagiri.app directory"), "{err}");
    }

    #[test]
    fn the_app_root_must_be_a_directory() {
        let symlink = bare_tar(|b| b.append_link(&mut update_entry(tar::EntryType::Symlink), "Asagiri.app", "/Applications/Other.app").unwrap());
        let err = refused(&symlink, "root symlink");
        assert!(err.contains("Asagiri.app must be a directory"), "{err}");
        let file = bare_tar(|b| one_byte(b, "Asagiri.app"));
        let err = refused(&file, "root file");
        assert!(err.contains("Asagiri.app must be a directory"), "{err}");
    }
}
