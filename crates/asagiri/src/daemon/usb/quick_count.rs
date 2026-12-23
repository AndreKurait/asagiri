//! The count of sessions in a row that ended within `QUICK` of starting,
//! after a device left (usb.rs's `note_left`): one more after a quick
//! session, back to 0 after a longer one, and the device let go (None) once
//! it reaches `MAX_QUICK`. Proved for every count the list can hold by
//! proofs/asagiri-usb-quick-count.rs.

/// Quick sessions in a row after which a device is left to the Mac.
pub(super) const MAX_QUICK: u32 = 5;

pub(super) fn quick_count(prev: Option<u32>, quick: bool) -> Option<u32> {
    let count = match (prev, quick) {
        (Some(p), true) => p + 1,
        (None, true) => 1,
        (_, false) => 0,
    };
    if count >= MAX_QUICK {
        return None;
    }
    Some(count)
}
