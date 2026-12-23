use vstd::prelude::*;

verus! {

/// The PNG signature: 89 'P' 'N' 'G' CR LF 1A LF.
spec fn png(s: Seq<u8>) -> bool {
    s.len() >= 8 && s[0] == 0x89u8 && s[1] == 80u8 && s[2] == 78u8 && s[3] == 71u8
        && s[4] == 13u8 && s[5] == 10u8 && s[6] == 0x1au8 && s[7] == 10u8
}

/// The JPEG start: FF D8 FF.
spec fn jpeg(s: Seq<u8>) -> bool {
    s.len() >= 3 && s[0] == 0xffu8 && s[1] == 0xd8u8 && s[2] == 0xffu8
}

/// WebP: "RIFF" at 0, "WEBP" at 8, and more than 12 bytes.
spec fn webp(s: Seq<u8>) -> bool {
    s.len() > 12 && s[0] == 82u8 && s[1] == 73u8 && s[2] == 70u8 && s[3] == 70u8
        && s[8] == 87u8 && s[9] == 69u8 && s[10] == 66u8 && s[11] == 80u8
}

/// The head that is read as text: the first 1024 bytes.
spec fn head_end(s: Seq<u8>) -> int {
    if s.len() < 1024 { s.len() as int } else { 1024 }
}

spec fn cont(b: u8) -> bool {
    0x80 <= b <= 0xbf
}

/// How many bytes the UTF-8 character at i takes within the first e bytes, for a well-formed
/// character of one to three bytes; 0 for an invalid or cut sequence and for four-byte characters
/// (no white space and no byte-order mark lies outside the first 65536 code points).
spec fn char_width(s: Seq<u8>, e: int, i: int) -> int {
    if i < e && s[i] < 0x80 {
        1
    } else if i + 2 <= e && 0xc2 <= s[i] <= 0xdf && cont(s[i + 1]) {
        2
    } else if i + 3 <= e && 0xe0 <= s[i] <= 0xef && cont(s[i + 1]) && cont(s[i + 2])
        && (s[i] != 0xe0 || s[i + 1] >= 0xa0) && (s[i] != 0xed || s[i + 1] < 0xa0) {
        3
    } else {
        0
    }
}

/// The code point of that character, decoded by the UTF-8 rules.
spec fn code_point(s: Seq<u8>, e: int, i: int) -> int {
    if char_width(s, e, i) == 1 {
        s[i] as int
    } else if char_width(s, e, i) == 2 {
        (s[i] - 0xc0) * 64 + (s[i + 1] - 0x80)
    } else {
        (s[i] - 0xe0) * 4096 + (s[i + 1] - 0x80) * 64 + (s[i + 2] - 0x80)
    }
}

/// Unicode White_Space, the set char::is_whitespace tests.
spec fn white(c: int) -> bool {
    (9 <= c <= 13) || c == 32 || c == 0x85 || c == 0xa0 || c == 0x1680 || (0x2000 <= c <= 0x200a)
        || c == 0x2028 || c == 0x2029 || c == 0x202f || c == 0x205f || c == 0x3000
}

spec fn mark_at(s: Seq<u8>, e: int, i: int) -> bool {
    0 <= i && char_width(s, e, i) > 0 && code_point(s, e, i) == 0xfeff
}

spec fn white_at(s: Seq<u8>, e: int, i: int) -> bool {
    0 <= i && char_width(s, e, i) > 0 && white(code_point(s, e, i))
}

/// Where the leading byte-order marks from i end.
spec fn after_marks(s: Seq<u8>, e: int, i: int) -> int
    decreases e - i,
{
    if mark_at(s, e, i) && i + char_width(s, e, i) <= e { after_marks(s, e, i + char_width(s, e, i)) } else { i }
}

/// Where the white space from i ends.
spec fn after_white(s: Seq<u8>, e: int, i: int) -> int
    decreases e - i,
{
    if white_at(s, e, i) && i + char_width(s, e, i) <= e { after_white(s, e, i + char_width(s, e, i)) } else { i }
}

/// Where the text of the head starts: after its marks, then its white space.
spec fn text_start(s: Seq<u8>) -> int {
    after_white(s, head_end(s), after_marks(s, head_end(s), 0))
}

/// "<svg" at j, within the head.
spec fn svg_at(s: Seq<u8>, e: int, j: int) -> bool {
    0 <= j && j + 4 <= e && s[j] == 60u8 && s[j + 1] == 115u8 && s[j + 2] == 118u8 && s[j + 3] == 103u8
}

/// "<?xml" at j, within the head.
spec fn xml_at(s: Seq<u8>, e: int, j: int) -> bool {
    0 <= j && j + 5 <= e && s[j] == 60u8 && s[j + 1] == 63u8 && s[j + 2] == 120u8 && s[j + 3] == 109u8
        && s[j + 4] == 108u8
}

/// SVG text: the head's text starts with "<svg", or with "<?xml" and holds "<svg" later on.
spec fn svg_text(s: Seq<u8>) -> bool {
    let e = head_end(s);
    let t = text_start(s);
    svg_at(s, e, t) || (xml_at(s, e, t) && exists|j: int| t <= j && #[trigger] svg_at(s, e, j))
}

fn mime(bytes: &[u8]) -> (result: Option<&'static str>)
    ensures
        png(bytes@) ==> result == Some("image/png"),
        !png(bytes@) && jpeg(bytes@) ==> result == Some("image/jpeg"),
        !png(bytes@) && !jpeg(bytes@) && webp(bytes@) ==> result == Some("image/webp"),
        !png(bytes@) && !jpeg(bytes@) && !webp(bytes@) && svg_text(bytes@) ==> result == Some("image/svg+xml"),
        !png(bytes@) && !jpeg(bytes@) && !webp(bytes@) && !svg_text(bytes@) ==> result == None::<&'static str>,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = mime(&empty);
    assert(r == None::<&'static str>);
    // 89 P N G CR LF 1A LF
    let p: [u8; 8] = [0x89, 80, 78, 71, 13, 10, 0x1a, 10];
    let r = mime(&p);
    assert(r == Some("image/png"));
    let jp: [u8; 3] = [0xff, 0xd8, 0xff];
    let r = mime(&jp);
    assert(r == Some("image/jpeg"));
    // "RIFF" 0 0 0 0 "WEBP" "V"
    let w: [u8; 13] = [82, 73, 70, 70, 0, 0, 0, 0, 87, 69, 66, 80, 86];
    let r = mime(&w);
    assert(r == Some("image/webp"));
    // twelve bytes are not enough for WebP, and are not SVG text
    let w12: [u8; 12] = [82, 73, 70, 70, 0, 0, 0, 0, 87, 69, 66, 80];
    let r = mime(&w12);
    assert(r == None::<&'static str>) by {
        assert(!mark_at(w12@, 12, 0));
        assert(!white_at(w12@, 12, 0));
    }
    // a byte-order mark, a no-break space (C2 A0), a line feed, then "<svg"
    let marked: [u8; 10] = [0xef, 0xbb, 0xbf, 0xc2, 0xa0, 10, 60, 115, 118, 103];
    let r = mime(&marked);
    assert(r == Some("image/svg+xml")) by {
        assert(mark_at(marked@, 10, 0));
        assert(!mark_at(marked@, 10, 3));
        assert(after_marks(marked@, 10, 0) == 3) by { reveal_with_fuel(after_marks, 3); }
        assert(white_at(marked@, 10, 3));
        assert(white_at(marked@, 10, 5));
        assert(!white_at(marked@, 10, 6));
        assert(after_white(marked@, 10, 3) == 6) by { reveal_with_fuel(after_white, 4); }
        assert(svg_at(marked@, 10, 6));
    }
    // "<?xml" then a space, then "<svg"
    let x: [u8; 10] = [60, 63, 120, 109, 108, 32, 60, 115, 118, 103];
    let r = mime(&x);
    assert(r == Some("image/svg+xml")) by {
        assert(!mark_at(x@, 10, 0));
        assert(!white_at(x@, 10, 0));
        assert(xml_at(x@, 10, 0));
        assert(svg_at(x@, 10, 6));
    }
    // "<?xml" with no "<svg"
    let bare: [u8; 5] = [60, 63, 120, 109, 108];
    let r = mime(&bare);
    assert(r == None::<&'static str>) by {
        assert(!mark_at(bare@, 5, 0));
        assert(!white_at(bare@, 5, 0));
    }
    // "<h><svg": an svg tag that is not at the start
    let html: [u8; 7] = [60, 104, 62, 60, 115, 118, 103];
    let r = mime(&html);
    assert(r == None::<&'static str>) by {
        assert(!mark_at(html@, 7, 0));
        assert(!white_at(html@, 7, 0));
    }
    // an overlong E0 82 A0 is not a no-break space
    let overlong: [u8; 7] = [0xe0, 0x82, 0xa0, 60, 115, 118, 103];
    let r = mime(&overlong);
    assert(r == None::<&'static str>) by {
        assert(!mark_at(overlong@, 7, 0));
        assert(!white_at(overlong@, 7, 0));
    }
}

}
