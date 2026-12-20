//! Whether a guest error says that a layer the container needs is not
//! unpacked in the guest: it names `layer sha256:` and ends with
//! ` is not unpacked`. Proved for every message by
//! proofs/asagiri-engine-is-missing-unpacked-layer-error.rs.

// The prover needs the words below as byte arrays, not byte strings.

/// The words that name the layer.
#[allow(clippy::byte_char_slices)]
const LAYER: [u8; 13] = [b'l', b'a', b'y', b'e', b'r', b' ', b's', b'h', b'a', b'2', b'5', b'6', b':'];

/// The words the message ends with.
#[allow(clippy::byte_char_slices)]
const NOT_UNPACKED: [u8; 16] = [b' ', b'i', b's', b' ', b'n', b'o', b't', b' ', b'u', b'n', b'p', b'a', b'c', b'k', b'e', b'd'];

pub(super) fn is_missing_unpacked_layer_error(msg: &str) -> bool {
    let bytes = msg.as_bytes();
    if bytes.len() < NOT_UNPACKED.len() {
        return false;
    }
    let tail = bytes.len() - NOT_UNPACKED.len();
    let mut index = 0;
    while index < NOT_UNPACKED.len() {
        if bytes[tail + index] != NOT_UNPACKED[index] {
            return false;
        }
        index += 1;
    }
    let mut start = 0;
    while start <= bytes.len() - LAYER.len() {
        let mut matched = 0;
        while matched < LAYER.len() && bytes[start + matched] == LAYER[matched] {
            matched += 1;
        }
        if matched == LAYER.len() {
            return true;
        }
        start += 1;
    }
    false
}
