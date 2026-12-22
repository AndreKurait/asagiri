//! Go's `formatOctal` for one tar header field.

/// Go's `formatOctal`: zero-padded to the field less one byte, then as a
/// string; 0 when it does not fit, as `fits` (Go's `fitsInOctal`) decides.
pub(super) fn put_octal(field: &mut [u8], x: i128, fits: impl Fn(usize, i128) -> bool) {
    let mut v = if fits(field.len(), x) { x } else { 0 };
    let mut i = field.len() - 1;
    // The NUL after the digits; a one-byte field only has room for the digit 0.
    field[i] = if i == 0 { b'0' } else { 0 };
    while i > 0 {
        i -= 1;
        field[i] = b'0' + (v % 8) as u8;
        v /= 8;
    }
}
