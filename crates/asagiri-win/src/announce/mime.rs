//! What kind of picture the bytes are, from how they start: the PNG, JPEG
//! and WebP signatures, then SVG text. The SVG test reads the first 1024
//! bytes, skips any byte-order marks (EF BB BF) and then any white space
//! (Rust's `char::is_whitespace`, in its UTF-8 bytes), and asks for `<svg`
//! there, or for `<?xml` there and `<svg` further on. That is what reading
//! the head with `String::from_utf8_lossy`, `trim_start_matches('\u{feff}')`
//! and `trim_start` gave: a cut or invalid UTF-8 sequence is neither a mark
//! nor white space, and every ASCII byte keeps its place.

pub(super) fn mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 8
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
    if bytes.len() >= 3 && bytes[0] == 0xff && bytes[1] == 0xd8 && bytes[2] == 0xff {
        return Some("image/jpeg");
    }
    if bytes.len() > 12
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
    let end = std::cmp::min(bytes.len(), 1024);
    let mut i = 0usize;
    while i + 3 <= end && bytes[i] == 0xef && bytes[i + 1] == 0xbb && bytes[i + 2] == 0xbf {
        i += 3;
    }
    loop {
        let width = if i < end && matches!(bytes[i], b'\t'..=b'\r' | b' ') {
            1
        } else if i + 2 <= end && bytes[i] == 0xc2 && matches!(bytes[i + 1], 0x85 | 0xa0) {
            2
        } else if i + 3 <= end
            && ((bytes[i] == 0xe1 && bytes[i + 1] == 0x9a && bytes[i + 2] == 0x80)
                || (bytes[i] == 0xe2 && bytes[i + 1] == 0x80 && matches!(bytes[i + 2], 0x80..=0x8a | 0xa8 | 0xa9 | 0xaf))
                || (bytes[i] == 0xe2 && bytes[i + 1] == 0x81 && bytes[i + 2] == 0x9f)
                || (bytes[i] == 0xe3 && bytes[i + 1] == 0x80 && bytes[i + 2] == 0x80))
        {
            3
        } else {
            0
        };
        if width == 0 {
            break;
        }
        i += width;
    }
    if i + 4 <= end && bytes[i] == b'<' && bytes[i + 1] == b's' && bytes[i + 2] == b'v' && bytes[i + 3] == b'g' {
        return Some("image/svg+xml");
    }
    let xml = i + 5 <= end
        && bytes[i] == b'<'
        && bytes[i + 1] == b'?'
        && bytes[i + 2] == b'x'
        && bytes[i + 3] == b'm'
        && bytes[i + 4] == b'l';
    if !xml {
        return None;
    }
    let mut j = i;
    while j + 4 <= end {
        if bytes[j] == b'<' && bytes[j + 1] == b's' && bytes[j + 2] == b'v' && bytes[j + 3] == b'g' {
            return Some("image/svg+xml");
        }
        j += 1;
    }
    None
}
