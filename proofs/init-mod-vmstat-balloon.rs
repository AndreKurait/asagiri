use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:decimal */

/* EXECUTABLE_ITEMS:vmstat */

spec fn is_digit(byte: u8) -> bool {
    b'0' <= byte <= b'9'
}

// Where the digits start: after one leading '+' that is not the whole input.
spec fn start(bytes: Seq<u8>) -> int {
    if bytes.len() > 1 && bytes[0] == b'+' { 1 } else { 0 }
}

// The decimal value of bytes[from..end]; None for a non-digit or a value
// beyond u64::MAX. Leading zeroes are valid.
spec fn prefix(bytes: Seq<u8>, from: int, end: int) -> Option<int>
    decreases end - from,
{
    if end <= from {
        Some(0)
    } else {
        match prefix(bytes, from, end - 1) {
            None => None,
            Some(previous) => {
                let next = previous * 10 + (bytes[end - 1] as int - b'0' as int);
                if !is_digit(bytes[end - 1]) || next > u64::MAX {
                    None
                } else {
                    Some(next)
                }
            },
        }
    }
}

proof fn rejected_prefix_stays_rejected(bytes: Seq<u8>, from: int, at: int, end: int)
    requires
        from <= at <= end,
        prefix(bytes, from, at) == None::<int>,
    ensures prefix(bytes, from, end) == None::<int>,
    decreases end - at,
{
    if at < end {
        rejected_prefix_stays_rejected(bytes, from, at, end - 1);
    }
}

// Every accepted byte after the start is a digit.
proof fn accepted_digits(bytes: Seq<u8>, from: int, end: int)
    requires
        from <= end,
        prefix(bytes, from, end) is Some,
    ensures forall|i: int| from <= i < end ==> is_digit(#[trigger] bytes[i]),
    decreases end - from,
{
    if from < end {
        accepted_digits(bytes, from, end - 1);
    }
}

// str::parse::<u64>, as decimal_u64 reads it.
spec fn decimal(bytes: Seq<u8>) -> Option<u64> {
    if bytes.len() == 0 {
        None
    } else {
        match prefix(bytes, start(bytes), bytes.len() as int) {
            Some(value) => Some(value as u64),
            None => None,
        }
    }
}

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

// The line [i, end) starts with `key`.
spec fn has_key(s: Seq<u8>, i: int, end: int, key: Seq<u8>) -> bool {
    end - i >= key.len() && s.subrange(i, i + key.len()) =~= key
}

// The count on the last line from `i` on that starts with `key` (the rest of
// that line, trimmed and read as a u64; None when it does not read), or
// `found` when no line from `i` on starts with it.
spec fn last_count(s: Seq<u8>, key: Seq<u8>, i: int, found: Option<u64>) -> Option<u64>
    decreases s.len() + 1 - i via last_count_decreases
{
    if i < 0 || i >= s.len() {
        found
    } else {
        let end = line_end(s, i);
        last_count(s, key, end + 1, if has_key(s, i, end, key) {
            decimal(trimmed(s.subrange(i + key.len(), end)))
        } else {
            found
        })
    }
}

#[via_fn]
proof fn last_count_decreases(s: Seq<u8>, key: Seq<u8>, i: int, found: Option<u64>) {
    if !(i < 0 || i >= s.len()) {
        line_end_bounds(s, i);
    }
}

// The net balloon pages in KiB: inflated less deflated (0 when more were
// deflated), times the page size, at most u64::MAX.
spec fn net_kib(inflate: Option<u64>, deflate: Option<u64>, page_kib: u64) -> Option<u64> {
    match (inflate, deflate) {
        (Some(i), Some(d)) => {
            let pages: int = if i >= d { i - d } else { 0 };
            Some(if pages * page_kib > u64::MAX { u64::MAX } else { (pages * page_kib) as u64 })
        },
        _ => None,
    }
}

// The words that start the two lines, each with its space.
spec fn inflate_word() -> Seq<u8> {
    seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ']
}

spec fn deflate_word() -> Seq<u8> {
    seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ']
}

fn vmstat_balloon(s: &[u8], page_kib: u64, trim: impl Fn(&[u8]) -> &[u8], parse: impl Fn(&[u8]) -> Option<u64>) -> (result: Option<u64>)
    requires
        forall|x: &[u8]| trim.requires((x,)),
        forall|x: &[u8], r: &[u8]| trim.ensures((x,), r) ==> r@ == trimmed(x@),
        forall|x: &[u8]| parse.requires((x,)),
        forall|x: &[u8], r: Option<u64>| parse.ensures((x,), r) ==> r == decimal(x@),
    ensures
        result == net_kib(last_count(s@, inflate_word(), 0, None), last_count(s@, deflate_word(), 0, None), page_kib),
        result is Some ==> last_count(s@, inflate_word(), 0, None) is Some && last_count(s@, deflate_word(), 0, None) is Some,
{
/* EXECUTABLE_BODY:vmstat */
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

fn decimal_u64(bytes: &[u8]) -> (result: Option<u64>)
    ensures
        // What str::parse::<u64> accepts: a nonempty input, an optional '+'
        // before digits, the exact value when it fits.
        match result {
            Some(value) => bytes@.len() > 0
                && prefix(bytes@, start(bytes@), bytes@.len() as int) == Some(value as int),
            None => bytes@.len() == 0 || prefix(bytes@, start(bytes@), bytes@.len() as int) == None::<int>,
        },
        // An accepted number has at least one digit and every byte after the
        // optional '+' is one.
        result is Some ==> start(bytes@) < bytes@.len(),
        result == decimal(bytes@),
{
/* EXECUTABLE_BODY:decimal */
}

fn main() {
    // The test's /proc/vmstat: (262144 - 65536) pages of 4 KiB.
    let text: [u8; 63] = [b'n', b'r', b'_', b'f', b'r', b'e', b'e', b'_', b'p', b'a', b'g', b'e', b's', b' ', b'1', b'0', b'0', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'2', b'6', b'2', b'1', b'4', b'4', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'6', b'5', b'5', b'3', b'6', b'\n'];
    assert(text@ =~= seq![b'n', b'r', b'_', b'f', b'r', b'e', b'e', b'_', b'p', b'a', b'g', b'e', b's', b' ', b'1', b'0', b'0', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'2', b'6', b'2', b'1', b'4', b'4', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'6', b'5', b'5', b'3', b'6', b'\n']);
    assert(last_count(seq![b'n', b'r', b'_', b'f', b'r', b'e', b'e', b'_', b'p', b'a', b'g', b'e', b's', b' ', b'1', b'0', b'0', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'2', b'6', b'2', b'1', b'4', b'4', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'6', b'5', b'5', b'3', b'6', b'\n'], inflate_word(), 0, None) == Some(262144u64)) by (compute);
    assert(last_count(seq![b'n', b'r', b'_', b'f', b'r', b'e', b'e', b'_', b'p', b'a', b'g', b'e', b's', b' ', b'1', b'0', b'0', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'2', b'6', b'2', b'1', b'4', b'4', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'6', b'5', b'5', b'3', b'6', b'\n'], deflate_word(), 0, None) == Some(65536u64)) by (compute);
    let r = vmstat_balloon(&text, 4, str_trim, decimal_u64);
    assert(r == Some(786432u64));
    // More deflated than inflated is 0.
    let text: [u8; 38] = [b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'1', b'0', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'2', b'0', b'\n'];
    assert(text@ =~= seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'1', b'0', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'2', b'0', b'\n']);
    assert(last_count(seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'1', b'0', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'2', b'0', b'\n'], inflate_word(), 0, None) == Some(10u64)) by (compute);
    assert(last_count(seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'1', b'0', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'2', b'0', b'\n'], deflate_word(), 0, None) == Some(20u64)) by (compute);
    let r = vmstat_balloon(&text, 4, str_trim, decimal_u64);
    assert(r == Some(0u64));
    // Neither line.
    let text: [u8; 18] = [b'n', b'r', b'_', b'f', b'r', b'e', b'e', b'_', b'p', b'a', b'g', b'e', b's', b' ', b'1', b'0', b'0', b'\n'];
    assert(text@ =~= seq![b'n', b'r', b'_', b'f', b'r', b'e', b'e', b'_', b'p', b'a', b'g', b'e', b's', b' ', b'1', b'0', b'0', b'\n']);
    assert(last_count(seq![b'n', b'r', b'_', b'f', b'r', b'e', b'e', b'_', b'p', b'a', b'g', b'e', b's', b' ', b'1', b'0', b'0', b'\n'], inflate_word(), 0, None) == None::<u64>) by (compute);
    assert(last_count(seq![b'n', b'r', b'_', b'f', b'r', b'e', b'e', b'_', b'p', b'a', b'g', b'e', b's', b' ', b'1', b'0', b'0', b'\n'], deflate_word(), 0, None) == None::<u64>) by (compute);
    let r = vmstat_balloon(&text, 4, str_trim, decimal_u64);
    assert(r == None::<u64>);
    // A later line that does not read clears the earlier one.
    let text: [u8; 53] = [b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'5', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'1', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'x'];
    assert(text@ =~= seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'5', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'1', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'x']);
    assert(last_count(seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'5', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'1', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'x'], inflate_word(), 0, None) == None::<u64>) by (compute);
    assert(last_count(seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'5', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'1', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'x'], deflate_word(), 0, None) == Some(1u64)) by (compute);
    let r = vmstat_balloon(&text, 4, str_trim, decimal_u64);
    assert(r == None::<u64>);
    // The product saturates.
    let text: [u8; 54] = [b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'1', b'8', b'4', b'4', b'6', b'7', b'4', b'4', b'0', b'7', b'3', b'7', b'0', b'9', b'5', b'5', b'1', b'6', b'1', b'5', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'0'];
    assert(text@ =~= seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'1', b'8', b'4', b'4', b'6', b'7', b'4', b'4', b'0', b'7', b'3', b'7', b'0', b'9', b'5', b'5', b'1', b'6', b'1', b'5', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'0']);
    assert(last_count(seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'1', b'8', b'4', b'4', b'6', b'7', b'4', b'4', b'0', b'7', b'3', b'7', b'0', b'9', b'5', b'5', b'1', b'6', b'1', b'5', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'0'], inflate_word(), 0, None) == Some(18446744073709551615u64)) by (compute);
    assert(last_count(seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'1', b'8', b'4', b'4', b'6', b'7', b'4', b'4', b'0', b'7', b'3', b'7', b'0', b'9', b'5', b'5', b'1', b'6', b'1', b'5', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'0'], deflate_word(), 0, None) == Some(0u64)) by (compute);
    let r = vmstat_balloon(&text, 4, str_trim, decimal_u64);
    assert(r == Some(18446744073709551615u64));
    // CRLF lines, a '+' and a no-break space, as str::trim and str::parse read them.
    let text: [u8; 41] = [b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'7', b'\r', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'+', b'2', 0xc2, 0xa0, b'\r', b'\n'];
    assert(text@ =~= seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'7', b'\r', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'+', b'2', 0xc2, 0xa0, b'\r', b'\n']);
    assert(last_count(seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'7', b'\r', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'+', b'2', 0xc2, 0xa0, b'\r', b'\n'], inflate_word(), 0, None) == Some(7u64)) by (compute);
    assert(last_count(seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b'7', b'\r', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e', b' ', b'+', b'2', 0xc2, 0xa0, b'\r', b'\n'], deflate_word(), 0, None) == Some(2u64)) by (compute);
    let r = vmstat_balloon(&text, 1, str_trim, decimal_u64);
    assert(r == Some(5u64));
    // A line without the space after the word is not the count.
    let text: [u8; 34] = [b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b' ', b'3', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e'];
    assert(text@ =~= seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b' ', b'3', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e']);
    assert(last_count(seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b' ', b'3', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e'], inflate_word(), 0, None) == Some(3u64)) by (compute);
    assert(last_count(seq![b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'i', b'n', b'f', b'l', b'a', b't', b'e', b' ', b' ', b'3', b'\n', b'b', b'a', b'l', b'l', b'o', b'o', b'n', b'_', b'd', b'e', b'f', b'l', b'a', b't', b'e'], deflate_word(), 0, None) == None::<u64>) by (compute);
    let r = vmstat_balloon(&text, 4, str_trim, decimal_u64);
    assert(r == None::<u64>);
    let empty: [u8; 0] = [];
    let r = vmstat_balloon(&empty, 4, str_trim, decimal_u64);
    assert(r == None::<u64>);
    let r = str_trim(&empty);
    assert(r@.len() == 0);
    let r = decimal_u64(&empty);
    assert(r == None::<u64>);
}

}
