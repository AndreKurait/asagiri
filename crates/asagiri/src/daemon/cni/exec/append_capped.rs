//! One chunk of a plugin's stdout or stderr kept under its cap: the part
//! that fits is appended, and a chunk that did not fit whole marks the
//! stream truncated (the mark is never cleared).

pub(super) fn append_capped(dst: &mut Vec<u8>, cap: usize, chunk: &[u8], trunc: &mut bool) {
    let room = cap.saturating_sub(dst.len());
    if room > 0 { dst.extend_from_slice(&chunk[..chunk.len().min(room)]); }
    if chunk.len() > room { *trunc = true; }
}
