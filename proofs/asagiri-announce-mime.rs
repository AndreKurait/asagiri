use vstd::prelude::*;

verus! {

// How many of the bytes are read as text for SVG: the first 1024.
spec fn window(b: Seq<u8>) -> int {
    if b.len() < 1024 { b.len() as int } else { 1024 }
}

// Two, three, four or five given bytes are at `i`, within the window.
spec fn at2(b: Seq<u8>, i: int, x: u8, y: u8) -> bool {
    0 <= i && i + 2 <= window(b) && b[i] == x && b[i + 1] == y
}

spec fn at3(b: Seq<u8>, i: int, x: u8, y: u8, z: u8) -> bool {
    0 <= i && i + 3 <= window(b) && b[i] == x && b[i + 1] == y && b[i + 2] == z
}

// `<svg` at `i`.
spec fn svg_at(b: Seq<u8>, i: int) -> bool {
    0 <= i && i + 4 <= window(b) && b[i] == b'<' && b[i + 1] == b's' && b[i + 2] == b'v' && b[i + 3] == b'g'
}

// `<?xml` at `i`.
spec fn xml_at(b: Seq<u8>, i: int) -> bool {
    0 <= i && i + 5 <= window(b) && b[i] == b'<' && b[i + 1] == b'?' && b[i + 2] == b'x' && b[i + 3] == b'm' && b[i + 4] == b'l'
}

// Past the byte order marks (U+FEFF, EF BB BF) from `i`.
spec fn bom_skip(b: Seq<u8>, i: int) -> int
    decreases window(b) - i,
{
    if at3(b, i, 0xef, 0xbb, 0xbf) { bom_skip(b, i + 3) } else { i }
}

// The UTF-8 length of the white space character (char::is_whitespace) at
// `i`, or 0 when none is there whole within the window: U+0009 to U+000D,
// U+0020; U+0085, U+00A0; U+1680, U+2000 to U+200A, U+2028, U+2029,
// U+202F, U+205F, U+3000.
spec fn ws_width(b: Seq<u8>, i: int) -> int {
    if 0 <= i && i < window(b) && (b[i] == 9 || b[i] == 10 || b[i] == 11 || b[i] == 12 || b[i] == 13 || b[i] == 32) {
        1
    } else if at2(b, i, 0xc2, 0x85) || at2(b, i, 0xc2, 0xa0) {
        2
    } else if at3(b, i, 0xe1, 0x9a, 0x80)
        || (0 <= i && i + 3 <= window(b) && b[i] == 0xe2 && b[i + 1] == 0x80 && ((0x80 <= b[i + 2] && b[i + 2] <= 0x8a) || b[i + 2] == 0xa8 || b[i + 2] == 0xa9 || b[i + 2] == 0xaf))
        || at3(b, i, 0xe2, 0x81, 0x9f)
        || at3(b, i, 0xe3, 0x80, 0x80) {
        3
    } else {
        0
    }
}

// Past the white space characters from `i`.
spec fn ws_skip(b: Seq<u8>, i: int) -> int
    decreases window(b) - i,
{
    if 0 <= i && ws_width(b, i) > 0 { ws_skip(b, i + ws_width(b, i)) } else { i }
}

// Where the text starts: after the byte order marks, then the white space.
spec fn text_start(b: Seq<u8>) -> int {
    ws_skip(b, bom_skip(b, 0))
}

// `<svg` somewhere from the text's start to the end of the window.
spec fn holds_svg(b: Seq<u8>) -> bool {
    exists|k: int| text_start(b) <= k && #[trigger] svg_at(b, k)
}

// 1 PNG, 2 JPEG, 3 WebP, 4 SVG, 0 none, checked in that order.
spec fn kind(b: Seq<u8>) -> int {
    if b.len() >= 8 && b[0] == 0x89 && b[1] == b'P' && b[2] == b'N' && b[3] == b'G' && b[4] == b'\r' && b[5] == b'\n' && b[6] == 0x1a && b[7] == b'\n' {
        1
    } else if b.len() >= 3 && b[0] == 0xff && b[1] == 0xd8 && b[2] == 0xff {
        2
    } else if b.len() > 12 && b[0] == b'R' && b[1] == b'I' && b[2] == b'F' && b[3] == b'F' && b[8] == b'W' && b[9] == b'E' && b[10] == b'B' && b[11] == b'P' {
        3
    } else if svg_at(b, text_start(b)) || (xml_at(b, text_start(b)) && holds_svg(b)) {
        4
    } else {
        0
    }
}

fn mime(bytes: &[u8]) -> (result: Option<&'static str>)
    ensures
        result.is_some() == (kind(bytes@) != 0),
        kind(bytes@) == 1 ==> result.unwrap()@ == "image/png"@,
        kind(bytes@) == 2 ==> result.unwrap()@ == "image/jpeg"@,
        kind(bytes@) == 3 ==> result.unwrap()@ == "image/webp"@,
        kind(bytes@) == 4 ==> result.unwrap()@ == "image/svg+xml"@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let png: [u8; 12] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', b'r', b'e', b's', b't'];
    let r = mime(&png);
    assert(r.is_some() && r.unwrap()@ == "image/png"@);
    let jpeg: [u8; 4] = [0xff, 0xd8, 0xff, 0xe0];
    let r = mime(&jpeg);
    assert(r.is_some() && r.unwrap()@ == "image/jpeg"@);
    let empty: [u8; 0] = [];
    let r = mime(&empty);
    assert(r.is_none());
    // The inputs of the retired kinds_are_told_from_the_bytes.
    let webp: [u8; 16] = [82, 73, 70, 70, 0, 0, 0, 0, 87, 69, 66, 80, 86, 80, 56, 32];
    let r = mime(&webp);
    assert(r.is_some() && r.unwrap()@ == "image/webp"@);
    // `<?xml version="1.0"?>\n<svg xmlns="http://www.w3.org/2000/svg"/>`
    let xml: [u8; 63] = [60, 63, 120, 109, 108, 32, 118, 101, 114, 115, 105, 111, 110, 61, 34, 49, 46, 48, 34, 63, 62, 10, 60, 115, 118, 103, 32, 120, 109, 108, 110, 115, 61, 34, 104, 116, 116, 112, 58, 47, 47, 119, 119, 119, 46, 119, 51, 46, 111, 114, 103, 47, 50, 48, 48, 48, 47, 115, 118, 103, 34, 47, 62];
    let r = mime(&xml);
    proof {
        assert(bom_skip(xml@, 0) == 0);
        assert(ws_skip(xml@, 0) == 0);
        assert(svg_at(xml@, 22));
    }
    assert(r.is_some() && r.unwrap()@ == "image/svg+xml"@);
    // `<html><svg/></html>`
    let html: [u8; 19] = [60, 104, 116, 109, 108, 62, 60, 115, 118, 103, 47, 62, 60, 47, 104, 116, 109, 108, 62];
    let r = mime(&html);
    proof {
        assert(bom_skip(html@, 0) == 0);
        assert(ws_skip(html@, 0) == 0);
    }
    assert(r.is_none());
    // Byte order marks, then a no-break space and a tab, then `<svg`.
    let spaced: [u8; 13] = [239, 187, 191, 239, 187, 191, 194, 160, 9, 60, 115, 118, 103];
    let r = mime(&spaced);
    proof {
        reveal_with_fuel(bom_skip, 3);
        reveal_with_fuel(ws_skip, 3);
        assert(bom_skip(spaced@, 0) == 6);
        assert(ws_skip(spaced@, 6) == 9);
    }
    assert(r.is_some() && r.unwrap()@ == "image/svg+xml"@);
    // A zero width space (U+200B) is not white space.
    let zwsp: [u8; 7] = [226, 128, 139, 60, 115, 118, 103];
    let r = mime(&zwsp);
    proof {
        assert(bom_skip(zwsp@, 0) == 0);
        assert(ws_skip(zwsp@, 0) == 0);
        assert(!xml_at(zwsp@, 0));
    }
    assert(r.is_none());
}

}
