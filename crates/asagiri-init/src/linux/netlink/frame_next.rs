//! One step of the netlink message walk over a received datagram (in
//! `dump_with` and `request_with`): whether the message at `off`, whose
//! header says `len` bytes, is whole within the `n` received bytes, and
//! where the next message starts. The caller reads the header; this
//! decides on it.

pub(super) fn frame_next(len: usize, off: usize, n: usize) -> Option<usize> {
    if len < 16 || off > n || len > n - off {
        return None;
    }
    // Messages are padded to four bytes; the last one may end unpadded.
    Some(off + ((len + 3) & !3))
}
