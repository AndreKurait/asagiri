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

// The index of the first ';' at or after `i`, or the length.
spec fn semicolon(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if i < 0 || i >= s.len() {
        s.len() as int
    } else if s[i] == b';' {
        i
    } else {
        semicolon(s, i + 1)
    }
}

spec fn lower(b: u8) -> int {
    if b'A' <= b <= b'Z' { b as int + 32 } else { b as int }
}

// The platform part of a Template: before the first ';', trimmed at both ends.
spec fn part_start(s: Seq<u8>) -> int {
    trim_start(s, 0, semicolon(s, 0))
}

spec fn part_end(s: Seq<u8>) -> int {
    trim_end(s, part_start(s), semicolon(s, 0))
}

spec fn matches_arch(s: Seq<u8>, arch: Seq<u8>) -> bool {
    part_end(s) - part_start(s) == arch.len()
        && forall|k: int| 0 <= k < arch.len() ==> lower(#[trigger] s[part_start(s) + k]) == lower(arch[k])
}

proof fn semicolon_facts(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
    ensures
        i <= semicolon(s, i) <= s.len(),
        forall|k: int| i <= k < semicolon(s, i) ==> #[trigger] s[k] != b';',
    decreases s.len() - i,
{
    if i < s.len() && s[i] != b';' {
        semicolon_facts(s, i + 1);
    }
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

fn platform_part_matches(template: &[u8], arch: &[u8]) -> (result: bool)
    ensures
        result == matches_arch(template@, arch@),
        result ==> 0 <= part_start(template@) <= part_end(template@) <= semicolon(template@, 0) <= template@.len(),
        result ==> forall|k: int| part_start(template@) <= k < part_end(template@) ==> #[trigger] template@[k] != b';',
{
/* EXECUTABLE_BODY */
}

fn main() {
    // x64;1033 is for x64 and not for arm64.
    let x64: [u8; 8] = [b'x', b'6', b'4', b';', b'1', b'0', b'3', b'3'];
    assert(semicolon(x64@, 3) == 3);
    assert(semicolon(x64@, 2) == 3);
    assert(semicolon(x64@, 1) == 3);
    assert(semicolon(x64@, 0) == 3);
    assert(trim_start(x64@, 0, 3) == 0);
    assert(trim_end(x64@, 0, 3) == 3);
    let arch: [u8; 3] = [b'x', b'6', b'4'];
    let r = platform_part_matches(&x64, &arch);
    assert(r);
    let arm: [u8; 5] = [b'a', b'r', b'm', b'6', b'4'];
    let r = platform_part_matches(&x64, &arm);
    assert(!r);
    // Arm64;1033 is for arm64, whatever the case, and not for x64.
    let arm64: [u8; 10] = [b'A', b'r', b'm', b'6', b'4', b';', b'1', b'0', b'3', b'3'];
    assert(semicolon(arm64@, 5) == 5);
    assert(semicolon(arm64@, 4) == 5);
    assert(semicolon(arm64@, 3) == 5);
    assert(semicolon(arm64@, 2) == 5);
    assert(semicolon(arm64@, 1) == 5);
    assert(semicolon(arm64@, 0) == 5);
    assert(trim_start(arm64@, 0, 5) == 0);
    assert(trim_end(arm64@, 0, 5) == 5);
    let r = platform_part_matches(&arm64, &arm);
    assert(r);
    let r = platform_part_matches(&arm64, &arch);
    assert(!r);
    // Intel;1033 is not for x64.
    let intel: [u8; 10] = [b'I', b'n', b't', b'e', b'l', b';', b'1', b'0', b'3', b'3'];
    assert(semicolon(intel@, 5) == 5);
    assert(semicolon(intel@, 4) == 5);
    assert(semicolon(intel@, 3) == 5);
    assert(semicolon(intel@, 2) == 5);
    assert(semicolon(intel@, 1) == 5);
    assert(semicolon(intel@, 0) == 5);
    assert(trim_start(intel@, 0, 5) == 0);
    assert(trim_end(intel@, 0, 5) == 5);
    let r = platform_part_matches(&intel, &arch);
    assert(!r);
    // " x64\u{3000};" : ASCII and ideographic spaces trimmed.
    let spaced: [u8; 8] = [0x20, b'x', b'6', b'4', 0xe3, 0x80, 0x80, b';'];
    assert(semicolon(spaced@, 7) == 7);
    assert(semicolon(spaced@, 6) == 7);
    assert(semicolon(spaced@, 5) == 7);
    assert(semicolon(spaced@, 4) == 7);
    assert(semicolon(spaced@, 3) == 7);
    assert(semicolon(spaced@, 2) == 7);
    assert(semicolon(spaced@, 1) == 7);
    assert(semicolon(spaced@, 0) == 7);
    assert(ws_at(spaced@, 0, 7) == 1);
    assert(trim_start(spaced@, 1, 7) == 1);
    assert(trim_start(spaced@, 0, 7) == 1);
    assert(ws_before(spaced@, 1, 7) == 3);
    assert(trim_end(spaced@, 1, 4) == 4);
    assert(trim_end(spaced@, 1, 7) == 4);
    let r = platform_part_matches(&spaced, &arch);
    assert(r);
    // "x6\u{a0}4": white space inside the part stays.
    let inside: [u8; 5] = [b'x', b'6', 0xc2, 0xa0, b'4'];
    assert(semicolon(inside@, 5) == 5);
    assert(semicolon(inside@, 4) == 5);
    assert(semicolon(inside@, 3) == 5);
    assert(semicolon(inside@, 2) == 5);
    assert(semicolon(inside@, 1) == 5);
    assert(semicolon(inside@, 0) == 5);
    assert(trim_start(inside@, 0, 5) == 0);
    assert(trim_end(inside@, 0, 5) == 5);
    let r = platform_part_matches(&inside, &arch);
    assert(!r);
    // No template and no arch.
    let empty: [u8; 0] = [];
    assert(semicolon(empty@, 0) == 0);
    assert(trim_start(empty@, 0, 0) == 0);
    assert(trim_end(empty@, 0, 0) == 0);
    let r = platform_part_matches(&empty, &empty);
    assert(r);
    let r = platform_part_matches(&empty, &arch);
    assert(!r);
}

}
