//! The header a frame gets once its body is written.

/// Fills the 6 header bytes reserved at `start` before the body was appended:
/// `len: u32 LE`, counting the kind and the body, then `kind: u16 LE`.
pub(super) fn finish_frame(out: &mut [u8], start: usize, kind: u16) {
    let len = (out.len() - start - 4) as u32;
    out[start] = len as u8;
    out[start + 1] = (len >> 8) as u8;
    out[start + 2] = (len >> 16) as u8;
    out[start + 3] = (len >> 24) as u8;
    out[start + 4] = kind as u8;
    out[start + 5] = (kind >> 8) as u8;
}
