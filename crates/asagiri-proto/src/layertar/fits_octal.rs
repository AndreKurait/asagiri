//! Whether a number fits a tar header's octal field.

/// Go's `fitsInOctal`: `x` has at most `width - 1` octal digits.
pub(super) fn fits_octal(width: usize, x: i128) -> bool {
    x >= 0 && x < (1i128 << ((width - 1) * 3))
}
