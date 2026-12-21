//! The only installer file names an update may stage and run:
//! `Asagiri-<version and arch>.msi`, at most 128 bytes of ASCII letters,
//! digits, `.`, `_` and `-`, with no `..` anywhere.

pub(super) fn valid_msi_name(name: &[u8]) -> bool {
    let len = name.len();
    if !(8..=128).contains(&len) {
        return false;
    }
    if name[0] != b'A' || name[1] != b's' || name[2] != b'a' || name[3] != b'g' || name[4] != b'i' || name[5] != b'r' || name[6] != b'i' || name[7] != b'-' {
        return false;
    }
    if name[len - 4] != b'.' || name[len - 3] != b'm' || name[len - 2] != b's' || name[len - 1] != b'i' {
        return false;
    }
    let mut index = 0usize;
    while index < len {
        match name[index] {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'-' => {}
            b'.' => {
                if index > 0 && name[index - 1] == b'.' {
                    return false;
                }
            }
            _ => return false,
        }
        index += 1;
    }
    true
}
