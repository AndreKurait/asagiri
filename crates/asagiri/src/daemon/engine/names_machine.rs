//! Whether a container name is the machine container's for a nonempty
//! `dev.asagiri.machine` label: `machine-<label>` after every leading `/`
//! (as `trim_start_matches('/')` removes them), exactly, in its case.
//! Proved for every name and label by proofs/asagiri-engine-names-machine.rs.

// The prover reads the prefix as a byte array, not a byte string.
#[allow(clippy::byte_char_slices)]
pub(super) fn names_machine(name: &str, label: &str) -> bool {
    let bytes = name.as_bytes();
    let tail = label.as_bytes();
    let prefix = [b'm', b'a', b'c', b'h', b'i', b'n', b'e', b'-'];
    let mut start = 0;
    while start < bytes.len() && bytes[start] == b'/' {
        start += 1;
    }
    let rest = bytes.len() - start;
    if tail.is_empty() || rest < prefix.len() || rest - prefix.len() != tail.len() {
        return false;
    }
    let mut index = 0;
    while index < rest {
        let expected = if index < prefix.len() { prefix[index] } else { tail[index - prefix.len()] };
        if bytes[start + index] != expected {
            return false;
        }
        index += 1;
    }
    true
}
