//! Whether a file beside a list file `name` is a temporary file a stopped
//! `replace` left behind (`<name>.<pid>.<n>.tmp`): it starts with `name` and
//! a `.`, ends with `.tmp`, and is not a kept `.corrupt-` copy. The list file
//! itself never matches. Proved by proofs/image-jsonfile-is-stale-temp.rs.

/// The mark of a kept copy of a damaged list, which is never removed.
// An array of bytes, not a byte string: the prover reads its elements.
#[allow(clippy::byte_char_slices)]
const CORRUPT: [u8; 9] = [b'.', b'c', b'o', b'r', b'r', b'u', b'p', b't', b'-'];

pub(super) fn is_stale_temp(file: &[u8], name: &[u8]) -> bool {
    let n = name.len();
    if file.len() <= n || file[n] != b'.' || file.len() < 4 {
        return false;
    }
    let mut index = 0;
    while index < n {
        if file[index] != name[index] {
            return false;
        }
        index += 1;
    }
    let end = file.len() - 4;
    if file[end] != b'.' || file[end + 1] != b't' || file[end + 2] != b'm' || file[end + 3] != b'p' {
        return false;
    }
    let mut start = 0;
    while CORRUPT.len() <= file.len() - start {
        let mut k = 0;
        while k < CORRUPT.len() && file[start + k] == CORRUPT[k] {
            k += 1;
        }
        if k == CORRUPT.len() {
            return false;
        }
        start += 1;
    }
    true
}
