//! Whether the host asked for containerd's API socket inside the VM
//! (`asagiri.containerd_api=1` on the kernel command line). Off unless the
//! host's containerd API setting is on: no socket is opened otherwise.

/// The kernel command line word that carries the setting, up to its value.
#[allow(clippy::byte_char_slices)]
const KEY: [u8; 23] = [
    b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'c', b'o', b'n', b't', b'a', b'i', b'n', b'e', b'r', b'd', b'_',
    b'a', b'p', b'i', b'=',
];

/// The words are split on ASCII whitespace; of the words that start with
/// `asagiri.containerd_api=`, the last one decides, and only the value `1`
/// turns the socket on.
pub(super) fn containerd_api_requested(cmdline: &str) -> bool {
    let bytes = cmdline.as_bytes();
    let mut requested = false;
    let mut index = 0;
    while index < bytes.len() {
        if matches!(bytes[index], b' ' | b'\t' | b'\n' | b'\x0c' | b'\r') {
            index += 1;
        } else {
            // A word starts here: it is compared with the key while its end is found.
            let start = index;
            let mut keyed = true;
            while index < bytes.len() && !matches!(bytes[index], b' ' | b'\t' | b'\n' | b'\x0c' | b'\r') {
                if index - start < KEY.len() && bytes[index] != KEY[index - start] {
                    keyed = false;
                }
                index += 1;
            }
            let length = index - start;
            // A later word with the key overrides an earlier one.
            if keyed && length >= KEY.len() {
                requested = length == KEY.len() + 1 && bytes[start + KEY.len()] == b'1';
            }
        }
    }
    requested
}
