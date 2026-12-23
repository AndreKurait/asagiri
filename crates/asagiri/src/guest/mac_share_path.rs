//! Whether a guest bind source lies under the Mac's share: `/mnt/mac`
//! followed by `/`. Only the prefix is checked; `.` and `..` components are
//! kept as they are, so `/mnt/mac/../etc` passes (its host path is `/../etc`)
//! and a caller that needs a contained path must resolve it itself.

pub(super) fn is_mac_share_path(guest_path: &[u8]) -> bool {
    guest_path.len() > 8
        && guest_path[0] == b'/'
        && guest_path[1] == b'm'
        && guest_path[2] == b'n'
        && guest_path[3] == b't'
        && guest_path[4] == b'/'
        && guest_path[5] == b'm'
        && guest_path[6] == b'a'
        && guest_path[7] == b'c'
        && guest_path[8] == b'/'
}
