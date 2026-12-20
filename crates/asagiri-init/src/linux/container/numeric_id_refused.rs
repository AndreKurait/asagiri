//! Whether a `--user` part that is a number must be refused as an id.

/// `u32::MAX`, which Linux reserves as INVALID_UID; ids are below it.
const ID_LIMIT: u64 = 4_294_967_295;

/// Whether `id` (one side of `user:group`) is a number that is not a valid
/// id: after one optional leading `+` or `-` it is nonempty and all ASCII
/// digits, and it is signed or its value is `u32::MAX` or more. Any other
/// text is a name to look up, never refused here.
// The prover has no u8::is_ascii_digit, so the byte range is spelled out.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn numeric_id_refused(id: &[u8]) -> bool {
    let signed = !id.is_empty() && (id[0] == b'+' || id[0] == b'-');
    let start = if signed { 1 } else { 0 };
    if start == id.len() {
        return false;
    }
    let mut value: u64 = 0;
    let mut index = start;
    while index < id.len() {
        if !matches!(id[index], b'0'..=b'9') {
            return false;
        }
        if value < ID_LIMIT {
            value = value * 10 + (id[index] - b'0') as u64;
        }
        index += 1;
    }
    signed || value >= ID_LIMIT
}
