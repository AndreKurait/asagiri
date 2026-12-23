//! Whether a Linux `/proc/<pid>/cmdline` (NUL-separated argv) belongs to
//! `asagiri hostrelay`: a non-empty argv[0] (an unreaped zombie has an empty
//! cmdline) followed by an argv[1] that is exactly `hostrelay`, then nothing
//! or more NUL-separated arguments. Proved for every input by
//! proofs/asagiri-hostrelay-is-hostrelay-cmdline.rs.

/// The argument `asagiri hostrelay` runs with (bytes, as the prover reads them).
#[allow(clippy::byte_char_slices)]
const HOSTRELAY: [u8; 9] = [b'h', b'o', b's', b't', b'r', b'e', b'l', b'a', b'y'];

pub(super) fn is_hostrelay_cmdline(cmdline: &[u8]) -> bool {
    // argv[0] ends at the first NUL; without one there is no argv[1].
    let mut end0 = 0;
    while end0 < cmdline.len() && cmdline[end0] != 0 {
        end0 += 1;
    }
    if end0 == 0 || end0 == cmdline.len() {
        return false;
    }
    // argv[1] runs from after that NUL to the next NUL or the end.
    let start1 = end0 + 1;
    let mut end1 = start1;
    while end1 < cmdline.len() && cmdline[end1] != 0 {
        end1 += 1;
    }
    if end1 - start1 != HOSTRELAY.len() {
        return false;
    }
    let mut k = 0;
    while k < HOSTRELAY.len() {
        if cmdline[start1 + k] != HOSTRELAY[k] {
            return false;
        }
        k += 1;
    }
    true
}
