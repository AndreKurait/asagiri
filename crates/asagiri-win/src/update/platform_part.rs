//! Whether an MSI's Template summary property (`Arm64;1033`, `x64;1033`:
//! the platform `wix build -arch` set, then the languages) is for `arch`:
//! the bytes before the first `;`, without the white space `str::trim`
//! removes at either end (Unicode White_Space, in UTF-8), are `arch` up to
//! ASCII case.

pub(super) fn platform_part_matches(template: &[u8], arch: &[u8]) -> bool {
    let mut end = 0usize;
    while end < template.len() && template[end] != b';' {
        end += 1;
    }
    let mut start = 0usize;
    let mut more = true;
    while more && start < end {
        let b = template[start];
        let width = if matches!(b, 0x09..=0x0d | 0x20) {
            1
        } else if b == 0xc2 && end - start >= 2 && matches!(template[start + 1], 0x85 | 0xa0) {
            2
        } else if end - start >= 3
            && ((b == 0xe1 && template[start + 1] == 0x9a && template[start + 2] == 0x80)
                || (b == 0xe2 && template[start + 1] == 0x80 && matches!(template[start + 2], 0x80..=0x8a | 0xa8 | 0xa9 | 0xaf))
                || (b == 0xe2 && template[start + 1] == 0x81 && template[start + 2] == 0x9f)
                || (b == 0xe3 && template[start + 1] == 0x80 && template[start + 2] == 0x80))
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
        let b = template[stop - 1];
        let width = if matches!(b, 0x09..=0x0d | 0x20) {
            1
        } else if stop - start >= 2 && template[stop - 2] == 0xc2 && matches!(b, 0x85 | 0xa0) {
            2
        } else if stop - start >= 3
            && ((template[stop - 3] == 0xe1 && template[stop - 2] == 0x9a && b == 0x80)
                || (template[stop - 3] == 0xe2 && template[stop - 2] == 0x80 && matches!(b, 0x80..=0x8a | 0xa8 | 0xa9 | 0xaf))
                || (template[stop - 3] == 0xe2 && template[stop - 2] == 0x81 && b == 0x9f)
                || (template[stop - 3] == 0xe3 && template[stop - 2] == 0x80 && b == 0x80))
        {
            3
        } else {
            0
        };
        stop -= width;
        more = width > 0;
    }
    if stop - start != arch.len() {
        return false;
    }
    let mut index = 0usize;
    while index < arch.len() {
        let have = match template[start + index] {
            c @ b'A'..=b'Z' => c + 32,
            c => c,
        };
        let want = match arch[index] {
            c @ b'A'..=b'Z' => c + 32,
            c => c,
        };
        if have != want {
            return false;
        }
        index += 1;
    }
    true
}
