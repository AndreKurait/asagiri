//! Whether a guest's `Hello.store_id` has the one form Asagiri accepts:
//! exactly 32 bytes, every one an ASCII hexadecimal digit of either case
//! (`validate_store_id` then lowercases it). The id becomes a path and key
//! component, so this keeps separators, dots, whitespace, NUL and non-ASCII
//! bytes out of it. Proved for every input by proofs/asagiri-guest-is-store-id.rs.

// The prover reads the byte ranges; u8::is_ascii_hexdigit has no specification here.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn is_store_id(store_id: &[u8]) -> bool {
    if store_id.len() != 32 {
        return false;
    }
    let mut index = 0;
    while index < store_id.len() {
        if !matches!(store_id[index], b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F') {
            return false;
        }
        index += 1;
    }
    true
}
