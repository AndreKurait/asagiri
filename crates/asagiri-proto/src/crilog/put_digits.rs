//! Fixed-width decimal digits written into a byte buffer.

/// Writes the last `width` decimal digits of `val` into `buf[pos..pos + width]`,
/// most significant first and zero-padded.
pub(super) fn put_digits(buf: &mut [u8], pos: usize, mut val: u32, width: usize) {
    let mut i = width;
    while i > 0 {
        i -= 1;
        buf[pos + i] = b'0' + (val % 10) as u8;
        val /= 10;
    }
}
