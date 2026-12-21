use vstd::prelude::*;

verus! {

// The UTF-8 encodings of the 25 Unicode White_Space characters, which
// char::is_whitespace and so str::trim use: U+0009 to U+000D and U+0020;
// U+0085 and U+00A0; U+1680, U+2000 to U+200A, U+2028, U+2029, U+202F,
// U+205F and U+3000.
spec fn ws1(a: u8) -> bool {
    (0x09 <= a <= 0x0d) || a == 0x20
}

spec fn ws2(a: u8, b: u8) -> bool {
    a == 0xc2 && (b == 0x85 || b == 0xa0)
}

spec fn ws3(a: u8, b: u8, c: u8) -> bool {
    (a == 0xe1 && b == 0x9a && c == 0x80)
        || (a == 0xe2 && b == 0x80 && ((0x80 <= c <= 0x8a) || c == 0xa8 || c == 0xa9 || c == 0xaf))
        || (a == 0xe2 && b == 0x81 && c == 0x9f)
        || (a == 0xe3 && b == 0x80 && c == 0x80)
}

// The length of the white space character that starts at `i`, inside [i, end); 0 when none does.
spec fn ws_at(s: Seq<u8>, i: int, end: int) -> int {
    if ws1(s[i]) {
        1
    } else if end - i >= 2 && ws2(s[i], s[i + 1]) {
        2
    } else if end - i >= 3 && ws3(s[i], s[i + 1], s[i + 2]) {
        3
    } else {
        0
    }
}

// The length of the white space character that ends at `j`, inside [start, j); 0 when none does.
spec fn ws_before(s: Seq<u8>, start: int, j: int) -> int {
    if ws1(s[j - 1]) {
        1
    } else if j - start >= 2 && ws2(s[j - 2], s[j - 1]) {
        2
    } else if j - start >= 3 && ws3(s[j - 3], s[j - 2], s[j - 1]) {
        3
    } else {
        0
    }
}

// Where [i, end) starts once leading white space is removed.
spec fn trim_start(s: Seq<u8>, i: int, end: int) -> int
    decreases end - i,
{
    if i < end && ws_at(s, i, end) > 0 {
        trim_start(s, i + ws_at(s, i, end), end)
    } else {
        i
    }
}

// Where [start, j) ends once trailing white space is removed.
spec fn trim_end(s: Seq<u8>, start: int, j: int) -> int
    decreases j - start,
{
    if j > start && ws_before(s, start, j) > 0 {
        trim_end(s, start, j - ws_before(s, start, j))
    } else {
        j
    }
}

// What str::trim keeps: the bounds of the bytes without white space at either end.
spec fn kept_start(s: Seq<u8>) -> int {
    trim_start(s, 0, s.len() as int)
}

spec fn kept_end(s: Seq<u8>) -> int {
    trim_end(s, kept_start(s), s.len() as int)
}

proof fn trim_start_bounds(s: Seq<u8>, i: int, end: int)
    requires
        0 <= i <= end,
    ensures
        i <= trim_start(s, i, end) <= end,
    decreases end - i,
{
    if i < end && ws_at(s, i, end) > 0 {
        trim_start_bounds(s, i + ws_at(s, i, end), end);
    }
}

proof fn trim_end_bounds(s: Seq<u8>, start: int, j: int)
    requires
        start <= j,
    ensures
        start <= trim_end(s, start, j) <= j,
    decreases j - start,
{
    if j > start && ws_before(s, start, j) > 0 {
        trim_end_bounds(s, start, j - ws_before(s, start, j));
    }
}

proof fn trim_start_stops(s: Seq<u8>, i: int, end: int)
    requires
        0 <= i <= end,
    ensures
        trim_start(s, i, end) < end ==> ws_at(s, trim_start(s, i, end), end) == 0,
    decreases end - i,
{
    if i < end && ws_at(s, i, end) > 0 {
        trim_start_stops(s, i + ws_at(s, i, end), end);
    }
}

proof fn trim_end_stops(s: Seq<u8>, start: int, j: int)
    requires
        start <= j,
    ensures
        trim_end(s, start, j) > start ==> ws_before(s, start, trim_end(s, start, j)) == 0,
    decreases j - start,
{
    if j > start && ws_before(s, start, j) > 0 {
        trim_end_stops(s, start, j - ws_before(s, start, j));
    }
}

// Fewer bytes to look at cannot make a white space character appear.
proof fn ws_at_shorter(s: Seq<u8>, i: int, end: int, shorter: int)
    requires
        i < shorter <= end,
        ws_at(s, i, end) == 0,
    ensures
        ws_at(s, i, shorter) == 0,
{
}

fn str_trim(bytes: &[u8]) -> (result: &[u8])
    ensures
        0 <= kept_start(bytes@) <= kept_end(bytes@) <= bytes@.len(),
        result@ == bytes@.subrange(kept_start(bytes@), kept_end(bytes@)),
        // Nothing that is kept starts or ends with white space.
        kept_start(bytes@) < kept_end(bytes@) ==> ws_at(bytes@, kept_start(bytes@), kept_end(bytes@)) == 0,
        kept_start(bytes@) < kept_end(bytes@) ==> ws_before(bytes@, kept_start(bytes@), kept_end(bytes@)) == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // " 42\u{a0}\r": an ASCII space before, a no-break space and a carriage return after.
    let padded: [u8; 6] = [0x20, b'4', b'2', 0xc2, 0xa0, 0x0d];
    assert(ws_at(padded@, 0, 6) == 1);
    assert(ws_at(padded@, 1, 6) == 0);
    assert(trim_start(padded@, 1, 6) == 1);
    assert(trim_start(padded@, 0, 6) == 1);
    assert(ws_before(padded@, 1, 6) == 1);
    assert(ws_before(padded@, 1, 5) == 2);
    assert(ws_before(padded@, 1, 3) == 0);
    assert(trim_end(padded@, 1, 3) == 3);
    assert(trim_end(padded@, 1, 5) == 3);
    assert(trim_end(padded@, 1, 6) == 3);
    let r = str_trim(&padded);
    assert(r@ =~= seq![b'4', b'2']);
    // Only white space (an ideographic space): nothing is kept.
    let blank: [u8; 3] = [0xe3, 0x80, 0x80];
    assert(ws_at(blank@, 0, 3) == 3);
    assert(trim_start(blank@, 3, 3) == 3);
    assert(trim_start(blank@, 0, 3) == 3);
    assert(trim_end(blank@, 3, 3) == 3);
    let r = str_trim(&blank);
    assert(r@.len() == 0);
    // A zero width space (U+200B) is not white space.
    let zwsp: [u8; 3] = [0xe2, 0x80, 0x8b];
    assert(ws_at(zwsp@, 0, 3) == 0);
    assert(trim_start(zwsp@, 0, 3) == 0);
    assert(ws_before(zwsp@, 0, 3) == 0);
    assert(trim_end(zwsp@, 0, 3) == 3);
    let r = str_trim(&zwsp);
    assert(r@ =~= zwsp@);
    let empty: [u8; 0] = [];
    let r = str_trim(&empty);
    assert(r@.len() == 0);
}

}
