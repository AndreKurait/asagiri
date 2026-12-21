//! How much of a lower-cased `dev.asagiri.domain` name is the name itself:
//! all of it, or all but a typed `.asagiri.localhost` or `.asagiri.local`.

/// The suffix of a container's local address on the Mac and Linux.
#[allow(clippy::byte_char_slices)]
const LOCALHOST: [u8; 18] = [
    b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't',
];

/// The suffix of its address on the local network.
#[allow(clippy::byte_char_slices)]
const LOCAL: [u8; 14] = [b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l'];

pub(super) fn chosen_name_len(d: &[u8]) -> usize {
    let n = d.len();
    if n >= LOCALHOST.len() {
        let start = n - LOCALHOST.len();
        let mut i = 0usize;
        while i < LOCALHOST.len() && d[start + i] == LOCALHOST[i] {
            i += 1;
        }
        if i == LOCALHOST.len() {
            return start;
        }
    }
    if n >= LOCAL.len() {
        let start = n - LOCAL.len();
        let mut i = 0usize;
        while i < LOCAL.len() && d[start + i] == LOCAL[i] {
            i += 1;
        }
        if i == LOCAL.len() {
            return start;
        }
    }
    n
}
