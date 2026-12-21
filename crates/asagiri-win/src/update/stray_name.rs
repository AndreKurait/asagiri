//! Which file names in the update staging directory clean-up deletes: every
//! `*.part` download, and every `asagiri-*.msi` installer except the staged
//! update `keep`, all compared up to ASCII case.

pub(super) fn stray_msi_or_part(name: &[u8], keep: Option<&[u8]>) -> bool {
    let len = name.len();
    if len >= 5
        && name[len - 5] == b'.'
        && matches!(name[len - 4], b'p' | b'P')
        && matches!(name[len - 3], b'a' | b'A')
        && matches!(name[len - 2], b'r' | b'R')
        && matches!(name[len - 1], b't' | b'T')
    {
        return true;
    }
    let asagiri = len >= 8
        && matches!(name[0], b'a' | b'A')
        && matches!(name[1], b's' | b'S')
        && matches!(name[2], b'a' | b'A')
        && matches!(name[3], b'g' | b'G')
        && matches!(name[4], b'i' | b'I')
        && matches!(name[5], b'r' | b'R')
        && matches!(name[6], b'i' | b'I')
        && name[7] == b'-';
    let msi = len >= 4
        && name[len - 4] == b'.'
        && matches!(name[len - 3], b'm' | b'M')
        && matches!(name[len - 2], b's' | b'S')
        && matches!(name[len - 1], b'i' | b'I');
    if !asagiri || !msi {
        return false;
    }
    let keep = match keep {
        Some(keep) => keep,
        None => return true,
    };
    if keep.len() != len {
        return true;
    }
    let mut index = 0usize;
    while index < len {
        let a = match name[index] {
            c @ b'A'..=b'Z' => c + 32,
            c => c,
        };
        let b = match keep[index] {
            c @ b'A'..=b'Z' => c + 32,
            c => c,
        };
        if a != b {
            return true;
        }
        index += 1;
    }
    false
}
