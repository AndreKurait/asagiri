//! Whether a lexically normalized `/proc/...` path is `/proc` itself or
//! traverses `/proc/<pid|self|thread-self>` magic links (`root`, `cwd`, `fd`,
//! `fdinfo`, `map_files`, or `task/<tid>/...`). The components are the text
//! after `/proc/` split at every `/`, as `str::split` gives them (an empty
//! one included); a pid is `self`, `thread-self` or one or more ASCII digits.
//! `task` alone or with one more component counts, so does
//! `task/<pid>/<link>`.

/// `/proc`, byte by byte.
#[allow(clippy::byte_char_slices)]
const PROC: [u8; 5] = [b'/', b'p', b'r', b'o', b'c'];
/// `/proc/`, byte by byte.
#[allow(clippy::byte_char_slices)]
const PROC_SLASH: [u8; 6] = [b'/', b'p', b'r', b'o', b'c', b'/'];
/// `self`, byte by byte.
#[allow(clippy::byte_char_slices)]
const SELF: [u8; 4] = [b's', b'e', b'l', b'f'];
/// `thread-self`, byte by byte.
#[allow(clippy::byte_char_slices)]
const THREAD_SELF: [u8; 11] = [b't', b'h', b'r', b'e', b'a', b'd', b'-', b's', b'e', b'l', b'f'];
/// `root`, byte by byte.
#[allow(clippy::byte_char_slices)]
const ROOT: [u8; 4] = [b'r', b'o', b'o', b't'];
/// `cwd`, byte by byte.
#[allow(clippy::byte_char_slices)]
const CWD: [u8; 3] = [b'c', b'w', b'd'];
/// `fd`, byte by byte.
#[allow(clippy::byte_char_slices)]
const FD: [u8; 2] = [b'f', b'd'];
/// `fdinfo`, byte by byte.
#[allow(clippy::byte_char_slices)]
const FDINFO: [u8; 6] = [b'f', b'd', b'i', b'n', b'f', b'o'];
/// `map_files`, byte by byte.
#[allow(clippy::byte_char_slices)]
const MAP_FILES: [u8; 9] = [b'm', b'a', b'p', b'_', b'f', b'i', b'l', b'e', b's'];
/// `task`, byte by byte.
#[allow(clippy::byte_char_slices)]
const TASK: [u8; 4] = [b't', b'a', b's', b'k'];

#[allow(clippy::manual_is_ascii_check)]
pub(super) fn proc_magic_path(clean: &str) -> bool {
    let b = clean.as_bytes();
    if b == PROC.as_slice() {
        return true;
    }
    if b.len() < PROC_SLASH.len() || &b[0..PROC_SLASH.len()] != PROC_SLASH.as_slice() {
        return false;
    }
    // The first four components: where each begins and ends, whether it is
    // all ASCII digits, and how many there are (at most four are read).
    let mut starts = [0usize; 4];
    let mut ends = [0usize; 4];
    let mut digits = [true; 4];
    let mut count = 0usize;
    let mut start = PROC_SLASH.len();
    loop {
        let mut end = start;
        let mut all_digits = true;
        while end < b.len() && b[end] != b'/' {
            if !matches!(b[end], b'0'..=b'9') {
                all_digits = false;
            }
            end += 1;
        }
        starts[count] = start;
        ends[count] = end;
        digits[count] = all_digits;
        count += 1;
        if end == b.len() || count == 4 {
            break;
        }
        start = end + 1;
    }
    let first = &b[starts[0]..ends[0]];
    let first_is_pid = first == SELF.as_slice() || first == THREAD_SELF.as_slice() || (!first.is_empty() && digits[0]);
    if !first_is_pid {
        return false;
    }
    if count == 1 {
        return true;
    }
    let second = &b[starts[1]..ends[1]];
    if second == ROOT.as_slice() || second == CWD.as_slice() || second == FD.as_slice() || second == FDINFO.as_slice() || second == MAP_FILES.as_slice() {
        return true;
    }
    if second != TASK.as_slice() {
        return false;
    }
    if count <= 3 {
        return true;
    }
    let third = &b[starts[2]..ends[2]];
    let fourth = &b[starts[3]..ends[3]];
    (third == SELF.as_slice() || third == THREAD_SELF.as_slice() || (!third.is_empty() && digits[2]))
        && (fourth == ROOT.as_slice() || fourth == CWD.as_slice() || fourth == FD.as_slice() || fourth == FDINFO.as_slice() || fourth == MAP_FILES.as_slice())
}
