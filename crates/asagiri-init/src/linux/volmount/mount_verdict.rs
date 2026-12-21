//! The decision of `validate_volume_mount`: whether a driver-option volume
//! mount may run, given its filesystem type, device and mount(2) flag word,
//! whether any of its fields holds a wire separator, and whether the device
//! is a `/dev` path.

/// mount(2)'s `MS_REMOUNT`.
pub(super) const MS_REMOUNT: u64 = 0x20;

/// mount(2)'s `MS_BIND`.
pub(super) const MS_BIND: u64 = 0x1000;

/// The mount flags a volume may carry: the bits of the daemon's `MOUNT_FLAGS`
/// table in crates/asagiri/src/daemon/volumes.rs (its pair; change both),
/// minus `MS_REMOUNT`, which is refused on its own: `MS_RDONLY`, `MS_NOSUID`,
/// `MS_NODEV`, `MS_NOEXEC`, `MS_SYNCHRONOUS`, `MS_MANDLOCK`, `MS_DIRSYNC`,
/// `MS_NOATIME`, `MS_NODIRATIME`, `MS_BIND`, `MS_REC`, `MS_RELATIME` and
/// `MS_STRICTATIME`. Anything else (`MS_MOVE`, a propagation bit, ...) is no
/// option the daemon can send. The tests check this against libc's names.
pub(super) const VOLUME_MOUNT_FLAGS: u64 = 0x0120_5cdf;

/// What `validate_volume_mount` decides, in the order it checks: a field
/// holds a wire separator (`ControlChar`), the flags ask for a remount
/// (`Remount`) or carry a bit outside `VOLUME_MOUNT_FLAGS` (`Flags`); a bind
/// of `virtiofs` in any ASCII case (`BindVirtiofs`) or of a device that is
/// not absolute (`BindRelative`), or a bind that may run once its source is
/// checked (`Bind`); otherwise a device the filesystem type does not take
/// (`BadDevice`), a type outside tmpfs, nfs, nfs4, cifs and smb3 (`Kind`),
/// or a mount that may run (`Allowed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MountVerdict {
    ControlChar,
    Remount,
    Flags,
    BindVirtiofs,
    BindRelative,
    Bind,
    BadDevice,
    Kind,
    Allowed,
}

/// `forged`: kind, device or data holds a TAB, LF, CR or NUL byte; `dev`:
/// the device is a `/dev` path (see `is_dev_path`).
pub(super) fn mount_verdict(kind: &[u8], device: &[u8], flags: u64, forged: bool, dev: bool) -> MountVerdict {
    if forged {
        return MountVerdict::ControlChar;
    }
    if flags & MS_REMOUNT != 0 {
        return MountVerdict::Remount;
    }
    if flags & !VOLUME_MOUNT_FLAGS != 0 {
        return MountVerdict::Flags;
    }
    if flags & MS_BIND != 0 {
        // `virtiofs` ignoring ASCII case: bit 0x20 set lowercases a letter,
        // and only the letter's two cases give that letter.
        let name = "virtiofs".as_bytes();
        let mut same = kind.len() == name.len();
        let mut index = 0;
        while same && index < name.len() {
            same = (kind[index] | 0x20) == name[index];
            index += 1;
        }
        if same {
            return MountVerdict::BindVirtiofs;
        }
        if device.is_empty() || device[0] != b'/' {
            return MountVerdict::BindRelative;
        }
        return MountVerdict::Bind;
    }
    if kind == "tmpfs".as_bytes() {
        if device.is_empty() || dev {
            return MountVerdict::BadDevice;
        }
    } else if kind == "nfs".as_bytes() || kind == "nfs4".as_bytes() {
        let mut colon = false;
        let mut index = 0;
        while !colon && index < device.len() {
            colon = device[index] == b':';
            index += 1;
        }
        if !colon || dev {
            return MountVerdict::BadDevice;
        }
    } else if kind == "cifs".as_bytes() || kind == "smb3".as_bytes() {
        if device.len() <= 2 || device[0] != b'/' || device[1] != b'/' || device[2] == b'/' {
            return MountVerdict::BadDevice;
        }
    } else {
        return MountVerdict::Kind;
    }
    MountVerdict::Allowed
}
