//! Whether `s[from..to]` is the name of a pod's own cgroup (keepers.rs
//! `is_valid_pod_proc_cgroup`): a 64-hex-digit id as `is_valid_pod_id`
//! takes it, or `asagiri-<64 hex digits>.scope`.

/// `asagiri-`, byte by byte.
#[allow(clippy::byte_char_slices)]
const SCOPE_PREFIX: [u8; 8] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'-'];
/// `.scope`, byte by byte.
#[allow(clippy::byte_char_slices)]
const SCOPE_SUFFIX: [u8; 6] = [b'.', b's', b'c', b'o', b'p', b'e'];

// The pinned Verus has no is_ascii_hexdigit, so the digit test is byte ranges.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn pod_cgroup_leaf(s: &[u8], from: usize, to: usize) -> bool {
    let len = to - from;
    let hex_from = if len == 64 {
        from
    } else if len == 78 {
        let mut k = 0usize;
        while k < 8 {
            if s[from + k] != SCOPE_PREFIX[k] {
                // Not `asagiri-`.
                return false;
            }
            k += 1;
        }
        let mut j = 0usize;
        while j < 6 {
            if s[from + 72 + j] != SCOPE_SUFFIX[j] {
                // Not `.scope`.
                return false;
            }
            j += 1;
        }
        from + 8
    } else {
        // Neither a pod id nor a scope by its length.
        return false;
    };
    let mut index = 0usize;
    while index < 64 {
        if !matches!(s[hex_from + index], b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F') {
            // Not a hex digit.
            return false;
        }
        index += 1;
    }
    true
}
