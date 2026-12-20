//! What `str::trim` keeps of a string's bytes: everything but the Unicode
//! White_Space characters (U+0009 to U+000D, U+0020, U+0085, U+00A0, U+1680,
//! U+2000 to U+200A, U+2028, U+2029, U+202F, U+205F, U+3000, in UTF-8) at
//! either end.

pub(super) fn str_trim(bytes: &[u8]) -> &[u8] {
    let end = bytes.len();
    let mut start = 0usize;
    let mut more = true;
    while more && start < end {
        let b = bytes[start];
        let width = if matches!(b, 0x09..=0x0d | 0x20) {
            1
        } else if b == 0xc2 && end - start >= 2 && matches!(bytes[start + 1], 0x85 | 0xa0) {
            2
        } else if end - start >= 3
            && ((b == 0xe1 && bytes[start + 1] == 0x9a && bytes[start + 2] == 0x80)
                || (b == 0xe2 && bytes[start + 1] == 0x80 && matches!(bytes[start + 2], 0x80..=0x8a | 0xa8 | 0xa9 | 0xaf))
                || (b == 0xe2 && bytes[start + 1] == 0x81 && bytes[start + 2] == 0x9f)
                || (b == 0xe3 && bytes[start + 1] == 0x80 && bytes[start + 2] == 0x80))
        {
            3
        } else {
            0
        };
        start += width;
        more = width > 0;
    }
    let mut stop = end;
    more = true;
    while more && stop > start {
        let b = bytes[stop - 1];
        let width = if matches!(b, 0x09..=0x0d | 0x20) {
            1
        } else if stop - start >= 2 && bytes[stop - 2] == 0xc2 && matches!(b, 0x85 | 0xa0) {
            2
        } else if stop - start >= 3
            && ((bytes[stop - 3] == 0xe1 && bytes[stop - 2] == 0x9a && b == 0x80)
                || (bytes[stop - 3] == 0xe2 && bytes[stop - 2] == 0x80 && matches!(b, 0x80..=0x8a | 0xa8 | 0xa9 | 0xaf))
                || (bytes[stop - 3] == 0xe2 && bytes[stop - 2] == 0x81 && b == 0x9f)
                || (bytes[stop - 3] == 0xe3 && bytes[stop - 2] == 0x80 && b == 0x80))
        {
            3
        } else {
            0
        };
        stop -= width;
        more = width > 0;
    }
    &bytes[start..stop]
}
