//! Whether a WSL distro is offered as a terminal shell (term.rs's
//! `shells`). Proved for every byte string by
//! proofs/win-term-listable-distro.rs.

/// The prefix of Asagiri's own distros, lowercase.
#[allow(clippy::byte_char_slices)]
const ASAGIRI: [u8; 7] = [b'a', b's', b'a', b'g', b'i', b'r', b'i'];

/// The prefix of Docker Desktop's distros, lowercase.
#[allow(clippy::byte_char_slices)]
const DOCKER_DESKTOP: [u8; 14] = [b'd', b'o', b'c', b'k', b'e', b'r', b'-', b'd', b'e', b's', b'k', b't', b'o', b'p'];

/// Neither Asagiri's own distro (it runs the engine) nor one of Docker
/// Desktop's (not for logging into), by prefix in any ASCII case, and a
/// plain name: ASCII letters, digits, `.`, `_` and `-` only, since it goes
/// into `wsl.exe -d <name>` unquoted.
// The prover reads the byte ranges directly; `is_ascii_alphanumeric` has no specification there.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn listable_distro(name: &[u8]) -> bool {
    let mut ours = name.len() >= ASAGIRI.len();
    let mut docker = name.len() >= DOCKER_DESKTOP.len();
    let mut index = 0;
    while index < name.len() {
        let b = name[index];
        if !matches!(b, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-') {
            return false;
        }
        let low = if matches!(b, b'A'..=b'Z') { b + 32 } else { b };
        if index < ASAGIRI.len() && low != ASAGIRI[index] {
            ours = false;
        }
        if index < DOCKER_DESKTOP.len() && low != DOCKER_DESKTOP[index] {
            docker = false;
        }
        index += 1;
    }
    !ours && !docker
}
