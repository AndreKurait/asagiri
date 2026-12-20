//! What kind of picture the bytes are, from how they start: PNG, JPEG and
//! WebP by their signatures, SVG when the first 1024 bytes, read as UTF-8
//! text after any byte order marks and then any Unicode white space, start
//! with `<svg`, or with `<?xml` and hold `<svg`.

pub(super) fn mime(bytes: &[u8]) -> Option<&'static str> {
    let len = bytes.len();
    if len >= 8
        && bytes[0] == 0x89
        && bytes[1] == b'P'
        && bytes[2] == b'N'
        && bytes[3] == b'G'
        && bytes[4] == b'\r'
        && bytes[5] == b'\n'
        && bytes[6] == 0x1a
        && bytes[7] == b'\n'
    {
        return Some("image/png");
    }
    if len >= 3 && bytes[0] == 0xff && bytes[1] == 0xd8 && bytes[2] == 0xff {
        return Some("image/jpeg");
    }
    if len > 12
        && bytes[0] == b'R'
        && bytes[1] == b'I'
        && bytes[2] == b'F'
        && bytes[3] == b'F'
        && bytes[8] == b'W'
        && bytes[9] == b'E'
        && bytes[10] == b'B'
        && bytes[11] == b'P'
    {
        return Some("image/webp");
    }
    let end = std::cmp::min(len, 1024);
    // Byte order marks (U+FEFF, EF BB BF), then white space (char::is_whitespace,
    // as UTF-8): a character cut off at `end` is neither.
    let mut i = 0;
    while i + 3 <= end && bytes[i] == 0xef && bytes[i + 1] == 0xbb && bytes[i + 2] == 0xbf {
        i += 3;
    }
    let mut white = true;
    while white {
        let one = i < end && matches!(bytes[i], b'\t' | b'\n' | 0x0b | 0x0c | b'\r' | b' ');
        // U+0085, U+00A0
        let two = i + 2 <= end && bytes[i] == 0xc2 && matches!(bytes[i + 1], 0x85 | 0xa0);
        // U+1680; U+2000 to U+200A, U+2028, U+2029, U+202F; U+205F; U+3000
        let three = i + 3 <= end
            && ((bytes[i] == 0xe1 && bytes[i + 1] == 0x9a && bytes[i + 2] == 0x80)
                || (bytes[i] == 0xe2 && bytes[i + 1] == 0x80 && matches!(bytes[i + 2], 0x80..=0x8a | 0xa8 | 0xa9 | 0xaf))
                || (bytes[i] == 0xe2 && bytes[i + 1] == 0x81 && bytes[i + 2] == 0x9f)
                || (bytes[i] == 0xe3 && bytes[i + 1] == 0x80 && bytes[i + 2] == 0x80));
        if one {
            i += 1;
        } else if two {
            i += 2;
        } else if three {
            i += 3;
        } else {
            white = false;
        }
    }
    let svg = i + 4 <= end && bytes[i] == b'<' && bytes[i + 1] == b's' && bytes[i + 2] == b'v' && bytes[i + 3] == b'g';
    let xml = i + 5 <= end && bytes[i] == b'<' && bytes[i + 1] == b'?' && bytes[i + 2] == b'x' && bytes[i + 3] == b'm' && bytes[i + 4] == b'l';
    // `<svg` anywhere in the rest of the 1024 bytes.
    let mut has_svg = false;
    let mut j = i;
    while !has_svg && j + 4 <= end {
        has_svg = bytes[j] == b'<' && bytes[j + 1] == b's' && bytes[j + 2] == b'v' && bytes[j + 3] == b'g';
        j += 1;
    }
    if svg || (xml && has_svg) {
        return Some("image/svg+xml");
    }
    None
}
