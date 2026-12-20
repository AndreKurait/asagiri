//! The check on a CRI image volume's `image_sub_path` once its leading and
//! trailing `/` are removed: no `..` segment (it would leave the image), no
//! `,` (it would add an option to the guest's `sub=` mount flag), no TAB,
//! LF or NUL (they would re-shape the guest's mount lines), and at most
//! 1024 bytes. The Verus contract uses this body.

/// The longest sub-path taken, in bytes.
const MAX_SUB_PATH: usize = 1024;

pub(super) fn sub_path_ok(p: &[u8]) -> bool {
    if p.len() > MAX_SUB_PATH {
        return false;
    }
    let mut index = 0;
    while index < p.len() {
        if matches!(p[index], b',' | b'\t' | b'\n' | 0) {
            return false;
        }
        if p[index] == b'.' && (index == 0 || p[index - 1] == b'/') && index + 1 < p.len() && p[index + 1] == b'.' && (index + 2 == p.len() || p[index + 2] == b'/') {
            return false;
        }
        index += 1;
    }
    true
}
