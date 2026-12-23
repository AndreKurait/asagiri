//! The length of a PAX record, whose decimal length field counts its own
//! digits.

/// Go's `formatPAXRecord` size: the `base` bytes of ` <key>=<value>\n` plus
/// the decimal digits of the total, which that total includes.
pub(super) fn pax_record_len(base: usize) -> usize {
    let mut base_digits = 1;
    let mut rest = base;
    while rest >= 10 {
        rest /= 10;
        base_digits += 1;
    }
    let mut size = base + base_digits;
    let mut size_digits = 1;
    let mut rest = size;
    while rest >= 10 {
        rest /= 10;
        size_digits += 1;
    }
    if size_digits + base != size {
        size = base + size_digits;
    }
    size
}
