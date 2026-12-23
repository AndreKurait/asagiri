//! Whether an Authenticode signer name, already trimmed, is Docker Inc
//! (serve.rs's is_docker_signer_name). Proved for every input by
//! proofs/win-serve-is-docker-signer-bytes.rs.

/// `Docker Inc` in ASCII lowercase.
#[allow(clippy::byte_char_slices)]
const DOCKER_INC: [u8; 10] = [b'd', b'o', b'c', b'k', b'e', b'r', b' ', b'i', b'n', b'c'];

/// `name.trim_end_matches('.')` equal to `Docker Inc` ignoring ASCII case,
/// as `str::eq_ignore_ascii_case` compares them. `.` is one byte in UTF-8
/// and no other character contains that byte, so stripping it byte by byte
/// strips the same characters.
// The prover has no u8::is_ascii_uppercase, so the byte range is spelled out.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn is_docker_signer_bytes(name: &[u8]) -> bool {
    let mut end = name.len();
    while end > 0 && name[end - 1] == b'.' {
        end -= 1;
    }
    if end != DOCKER_INC.len() {
        return false;
    }
    let mut i = 0;
    while i < end {
        let lower = if matches!(name[i], b'A'..=b'Z') { name[i] + 32 } else { name[i] };
        if lower != DOCKER_INC[i] {
            return false;
        }
        i += 1;
    }
    true
}
