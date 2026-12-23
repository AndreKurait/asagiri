//! Where a `--device` path of an unprivileged container lies, before any
//! filesystem check: under `/dev/` (not the directory itself), under
//! `/var/lib/kubelet/` (a CSI raw block volume, not the directory itself),
//! or outside both. A path with a `..` component (what `Path::components`
//! yields as `ParentDir`: two dots between slashes or the path's ends) is
//! outside. Proved for every string by proofs/init-hostopts-device-path-place.rs.

/// Where a device path lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DevicePlace {
    /// Under `/dev/`.
    Dev,
    /// Under `/var/lib/kubelet/`.
    Kubelet,
    /// Anywhere else, or with a `..` component.
    Outside,
}

/// `/dev/`.
#[allow(clippy::byte_char_slices)]
const DEV: [u8; 5] = [b'/', b'd', b'e', b'v', b'/'];

/// `/var/lib/kubelet/`.
#[allow(clippy::byte_char_slices)]
const KUBELET: [u8; 17] = [b'/', b'v', b'a', b'r', b'/', b'l', b'i', b'b', b'/', b'k', b'u', b'b', b'e', b'l', b'e', b't', b'/'];

pub(super) fn device_path_place(path: &str) -> DevicePlace {
    let bytes = path.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'.'
            && index + 1 < bytes.len()
            && bytes[index + 1] == b'.'
            && (index == 0 || bytes[index - 1] == b'/')
            && (index + 2 == bytes.len() || bytes[index + 2] == b'/')
        {
            return DevicePlace::Outside;
        }
        index += 1;
    }
    let mut dev = bytes.len() > DEV.len();
    let mut at = 0;
    while dev && at < DEV.len() {
        dev = bytes[at] == DEV[at];
        at += 1;
    }
    if dev {
        return DevicePlace::Dev;
    }
    let mut kubelet = bytes.len() > KUBELET.len();
    let mut at = 0;
    while kubelet && at < KUBELET.len() {
        kubelet = bytes[at] == KUBELET[at];
        at += 1;
    }
    if kubelet { DevicePlace::Kubelet } else { DevicePlace::Outside }
}
