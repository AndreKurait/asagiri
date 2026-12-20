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

// What str::trim keeps of these bytes.
spec fn trimmed(s: Seq<u8>) -> Seq<u8> {
    s.subrange(kept_start(s), kept_end(s))
}

// Where the line that starts at `i` ends: its '\n', or the end of the text.
spec fn line_end(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if i < 0 || i >= s.len() || s[i] == b'\n' {
        i
    } else {
        line_end(s, i + 1)
    }
}

proof fn line_end_bounds(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
    ensures
        i <= line_end(s, i) <= s.len(),
    decreases s.len() - i,
{
    if i < s.len() && s[i] != b'\n' {
        line_end_bounds(s, i + 1);
    }
}

proof fn line_end_is(s: Seq<u8>, i: int, end: int)
    requires
        0 <= i <= end <= s.len(),
        forall|k: int| i <= k < end ==> #[trigger] s[k] != b'\n',
        end == s.len() || s[end] == b'\n',
    ensures
        line_end(s, i) == end,
    decreases end - i,
{
    if i < end {
        line_end_is(s, i + 1, end);
    }
}

// The line [i, end) is for cgroup v2: it starts with "0::".
spec fn unified(s: Seq<u8>, i: int, end: int) -> bool {
    end - i >= 3 && s[i] == b'0' && s[i + 1] == b':' && s[i + 2] == b':'
}

// What trim_start_matches('/') keeps: the bytes without every '/' at the start.
spec fn without_slashes(x: Seq<u8>) -> Seq<u8>
    decreases x.len(),
{
    if x.len() > 0 && x[0] == b'/' {
        without_slashes(x.subrange(1, x.len() as int))
    } else {
        x
    }
}

proof fn without_slashes_facts(x: Seq<u8>)
    ensures
        without_slashes(x).len() > 0 ==> without_slashes(x)[0] != b'/',
    decreases x.len(),
{
    if x.len() > 0 && x[0] == b'/' {
        without_slashes_facts(x.subrange(1, x.len() as int));
    }
}

// The path on the first cgroup v2 line from `i` on; empty when none.
spec fn first_path(s: Seq<u8>, i: int) -> Seq<u8>
    decreases s.len() + 1 - i via first_path_decreases
{
    if i < 0 || i >= s.len() {
        Seq::empty()
    } else {
        let end = line_end(s, i);
        if unified(s, i, end) {
            without_slashes(trimmed(s.subrange(i + 3, end)))
        } else {
            first_path(s, end + 1)
        }
    }
}

#[via_fn]
proof fn first_path_decreases(s: Seq<u8>, i: int) {
    if !(i < 0 || i >= s.len()) {
        line_end_bounds(s, i);
    }
}

fn cgroup2_path(s: &[u8], trim: impl Fn(&[u8]) -> &[u8]) -> (result: &[u8])
    requires
        forall|x: &[u8]| trim.requires((x,)),
        forall|x: &[u8], r: &[u8]| trim.ensures((x,), r) ==> r@ == trimmed(x@),
    ensures
        result@ == first_path(s@, 0),
        result@.len() > 0 ==> result@[0] != b'/',
{
/* EXECUTABLE_BODY:path */
}

fn str_trim(bytes: &[u8]) -> (result: &[u8])
    ensures
        0 <= kept_start(bytes@) <= kept_end(bytes@) <= bytes@.len(),
        result@ == bytes@.subrange(kept_start(bytes@), kept_end(bytes@)),
        // Nothing that is kept starts or ends with white space.
        kept_start(bytes@) < kept_end(bytes@) ==> ws_at(bytes@, kept_start(bytes@), kept_end(bytes@)) == 0,
        kept_start(bytes@) < kept_end(bytes@) ==> ws_before(bytes@, kept_start(bytes@), kept_end(bytes@)) == 0,
{
/* EXECUTABLE_BODY:trim */
}

fn main() {
    // The test's WSL file: other hierarchies first, the root last.
    let text: [u8; 45] = [b'1', b'5', b':', b'n', b'a', b'm', b'e', b'=', b's', b'y', b's', b't', b'e', b'm', b'd', b':', b'/', b'\n', b'2', b':', b'm', b'e', b'm', b'o', b'r', b'y', b':', b'/', b'\n', b'1', b':', b'c', b'p', b'u', b's', b'e', b't', b':', b'/', b'\n', b'0', b':', b':', b'/', b'\n'];
    assert(text@ =~= seq![b'1', b'5', b':', b'n', b'a', b'm', b'e', b'=', b's', b'y', b's', b't', b'e', b'm', b'd', b':', b'/', b'\n', b'2', b':', b'm', b'e', b'm', b'o', b'r', b'y', b':', b'/', b'\n', b'1', b':', b'c', b'p', b'u', b's', b'e', b't', b':', b'/', b'\n', b'0', b':', b':', b'/', b'\n']);
    assert(first_path(seq![b'1', b'5', b':', b'n', b'a', b'm', b'e', b'=', b's', b'y', b's', b't', b'e', b'm', b'd', b':', b'/', b'\n', b'2', b':', b'm', b'e', b'm', b'o', b'r', b'y', b':', b'/', b'\n', b'1', b':', b'c', b'p', b'u', b's', b'e', b't', b':', b'/', b'\n', b'0', b':', b':', b'/', b'\n'], 0) =~= Seq::<u8>::empty()) by (compute);
    let r = cgroup2_path(&text, str_trim);
    assert(r@ =~= Seq::<u8>::empty());
    // The test's systemd hybrid file.
    let text: [u8; 73] = [b'1', b'2', b':', b'm', b'e', b'm', b'o', b'r', b'y', b':', b'/', b's', b'y', b's', b't', b'e', b'm', b'.', b's', b'l', b'i', b'c', b'e', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b's', b'e', b'r', b'v', b'i', b'c', b'e', b'\n', b'0', b':', b':', b'/', b's', b'y', b's', b't', b'e', b'm', b'.', b's', b'l', b'i', b'c', b'e', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b's', b'e', b'r', b'v', b'i', b'c', b'e', b'\n'];
    assert(text@ =~= seq![b'1', b'2', b':', b'm', b'e', b'm', b'o', b'r', b'y', b':', b'/', b's', b'y', b's', b't', b'e', b'm', b'.', b's', b'l', b'i', b'c', b'e', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b's', b'e', b'r', b'v', b'i', b'c', b'e', b'\n', b'0', b':', b':', b'/', b's', b'y', b's', b't', b'e', b'm', b'.', b's', b'l', b'i', b'c', b'e', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b's', b'e', b'r', b'v', b'i', b'c', b'e', b'\n']);
    assert(first_path(seq![b'1', b'2', b':', b'm', b'e', b'm', b'o', b'r', b'y', b':', b'/', b's', b'y', b's', b't', b'e', b'm', b'.', b's', b'l', b'i', b'c', b'e', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b's', b'e', b'r', b'v', b'i', b'c', b'e', b'\n', b'0', b':', b':', b'/', b's', b'y', b's', b't', b'e', b'm', b'.', b's', b'l', b'i', b'c', b'e', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b's', b'e', b'r', b'v', b'i', b'c', b'e', b'\n'], 0) =~= seq![b's', b'y', b's', b't', b'e', b'm', b'.', b's', b'l', b'i', b'c', b'e', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b's', b'e', b'r', b'v', b'i', b'c', b'e']) by (compute);
    let r = cgroup2_path(&text, str_trim);
    assert(r@ =~= seq![b's', b'y', b's', b't', b'e', b'm', b'.', b's', b'l', b'i', b'c', b'e', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b's', b'e', b'r', b'v', b'i', b'c', b'e']);
    // CRLF, spaces and several slashes; only the first 0:: line counts.
    let text: [u8; 18] = [b'0', b':', b':', b' ', b'/', b'/', b'a', b'/', b'b', b' ', b'\r', b'\n', b'0', b':', b':', b'/', b'c', b'\n'];
    assert(text@ =~= seq![b'0', b':', b':', b' ', b'/', b'/', b'a', b'/', b'b', b' ', b'\r', b'\n', b'0', b':', b':', b'/', b'c', b'\n']);
    assert(first_path(seq![b'0', b':', b':', b' ', b'/', b'/', b'a', b'/', b'b', b' ', b'\r', b'\n', b'0', b':', b':', b'/', b'c', b'\n'], 0) =~= seq![b'a', b'/', b'b']) by (compute);
    let r = cgroup2_path(&text, str_trim);
    assert(r@ =~= seq![b'a', b'/', b'b']);
    // No cgroup v2 line: the root.
    let text: [u8; 12] = [b'1', b':', b'c', b'p', b'u', b's', b'e', b't', b':', b'/', b'x', b'\n'];
    assert(text@ =~= seq![b'1', b':', b'c', b'p', b'u', b's', b'e', b't', b':', b'/', b'x', b'\n']);
    assert(first_path(seq![b'1', b':', b'c', b'p', b'u', b's', b'e', b't', b':', b'/', b'x', b'\n'], 0) =~= Seq::<u8>::empty()) by (compute);
    let r = cgroup2_path(&text, str_trim);
    assert(r@ =~= Seq::<u8>::empty());
    let empty: [u8; 0] = [];
    let r = str_trim(&empty);
    assert(r@.len() == 0);
    let r = cgroup2_path(&empty, str_trim);
    assert(r@.len() == 0);
}

}
