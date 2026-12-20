use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:decimal */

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

// What trim_end_matches("kB") keeps: the bytes without every "kB" at the end.
spec fn without_kb(x: Seq<u8>) -> Seq<u8>
    decreases x.len(),
{
    if x.len() >= 2 && x[x.len() - 2] == b'k' && x[x.len() - 1] == b'B' {
        without_kb(x.subrange(0, x.len() - 2))
    } else {
        x
    }
}

// The value in the rest of a field's line: trimmed, without its "kB"s,
// trimmed again and read as a u64.
spec fn field_value(rest: Seq<u8>) -> Option<u64> {
    decimal(trimmed(without_kb(trimmed(rest))))
}

// The value on the first line from `i` on that starts with `key`; None when
// no line does.
spec fn first_field(s: Seq<u8>, key: Seq<u8>, i: int) -> Option<u64>
    decreases s.len() + 1 - i via first_field_decreases
{
    if i < 0 || i >= s.len() {
        None
    } else {
        let end = line_end(s, i);
        if has_key(s, i, end, key) {
            field_value(s.subrange(i + key.len(), end))
        } else {
            first_field(s, key, end + 1)
        }
    }
}

#[via_fn]
proof fn first_field_decreases(s: Seq<u8>, key: Seq<u8>, i: int) {
    if !(i < 0 || i >= s.len()) {
        line_end_bounds(s, i);
    }
}

fn meminfo_field(s: &[u8], key: &[u8], trim: impl Fn(&[u8]) -> &[u8], parse: impl Fn(&[u8]) -> Option<u64>) -> (result: Option<u64>)
    requires
        forall|x: &[u8]| trim.requires((x,)),
        forall|x: &[u8], r: &[u8]| trim.ensures((x,), r) ==> r@ == trimmed(x@),
        forall|x: &[u8]| parse.requires((x,)),
        forall|x: &[u8], r: Option<u64>| parse.ensures((x,), r) ==> r == decimal(x@),
    ensures
        result == first_field(s@, key@, 0),
{
/* EXECUTABLE_BODY:field */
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
    let key0: [u8; 9] = [b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':'];
    let key1: [u8; 13] = [b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':'];
    let key2: [u8; 8] = [b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':'];
    let key3: [u8; 13] = [b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':'];
    // The test's fixtures: every field.
    let text: [u8; 168] = [b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'4', b'6', b'5', b'6', b'1', b'6', b'0', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'F', b'r', b'e', b'e', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'4', b'2', b'9', b'7', b'6', b'4', b'0', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'2', b'4', b'1', b'2', b'2', b'5', b'8', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b'L', b'i', b'm', b'i', b't', b':', b' ', b' ', b' ', b' ', b'1', b'2', b'3', b'2', b'8', b'0', b'8', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b' ', b'2', b'0', b'9', b'7', b'1', b'5', b'2', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'6', b'2', b'1', b'4', b'4', b' ', b'k', b'B', b'\n'];
    assert(text@ =~= seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'4', b'6', b'5', b'6', b'1', b'6', b'0', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'F', b'r', b'e', b'e', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'4', b'2', b'9', b'7', b'6', b'4', b'0', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'2', b'4', b'1', b'2', b'2', b'5', b'8', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b'L', b'i', b'm', b'i', b't', b':', b' ', b' ', b' ', b' ', b'1', b'2', b'3', b'2', b'8', b'0', b'8', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b' ', b'2', b'0', b'9', b'7', b'1', b'5', b'2', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'6', b'2', b'1', b'4', b'4', b' ', b'k', b'B', b'\n']);
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'4', b'6', b'5', b'6', b'1', b'6', b'0', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'F', b'r', b'e', b'e', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'4', b'2', b'9', b'7', b'6', b'4', b'0', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'2', b'4', b'1', b'2', b'2', b'5', b'8', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b'L', b'i', b'm', b'i', b't', b':', b' ', b' ', b' ', b' ', b'1', b'2', b'3', b'2', b'8', b'0', b'8', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b' ', b'2', b'0', b'9', b'7', b'1', b'5', b'2', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'6', b'2', b'1', b'4', b'4', b' ', b'k', b'B', b'\n'], seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':'], 0) == Some(24656160u64)) by (compute);
    assert(key0@ =~= seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':']);
    let r = meminfo_field(&text, &key0, str_trim, decimal_u64);
    assert(r == Some(24656160u64));
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'4', b'6', b'5', b'6', b'1', b'6', b'0', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'F', b'r', b'e', b'e', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'4', b'2', b'9', b'7', b'6', b'4', b'0', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'2', b'4', b'1', b'2', b'2', b'5', b'8', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b'L', b'i', b'm', b'i', b't', b':', b' ', b' ', b' ', b' ', b'1', b'2', b'3', b'2', b'8', b'0', b'8', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b' ', b'2', b'0', b'9', b'7', b'1', b'5', b'2', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'6', b'2', b'1', b'4', b'4', b' ', b'k', b'B', b'\n'], seq![b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':'], 0) == Some(24122580u64)) by (compute);
    assert(key1@ =~= seq![b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':']);
    let r = meminfo_field(&text, &key1, str_trim, decimal_u64);
    assert(r == Some(24122580u64));
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'4', b'6', b'5', b'6', b'1', b'6', b'0', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'F', b'r', b'e', b'e', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'4', b'2', b'9', b'7', b'6', b'4', b'0', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'2', b'4', b'1', b'2', b'2', b'5', b'8', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b'L', b'i', b'm', b'i', b't', b':', b' ', b' ', b' ', b' ', b'1', b'2', b'3', b'2', b'8', b'0', b'8', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b' ', b'2', b'0', b'9', b'7', b'1', b'5', b'2', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'6', b'2', b'1', b'4', b'4', b' ', b'k', b'B', b'\n'], seq![b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':'], 0) == Some(262144u64)) by (compute);
    assert(key2@ =~= seq![b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':']);
    let r = meminfo_field(&text, &key2, str_trim, decimal_u64);
    assert(r == Some(262144u64));
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'4', b'6', b'5', b'6', b'1', b'6', b'0', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'F', b'r', b'e', b'e', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'4', b'2', b'9', b'7', b'6', b'4', b'0', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'2', b'4', b'1', b'2', b'2', b'5', b'8', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b'L', b'i', b'm', b'i', b't', b':', b' ', b' ', b' ', b' ', b'1', b'2', b'3', b'2', b'8', b'0', b'8', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b' ', b'2', b'0', b'9', b'7', b'1', b'5', b'2', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'2', b'6', b'2', b'1', b'4', b'4', b' ', b'k', b'B', b'\n'], seq![b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':'], 0) == Some(2097152u64)) by (compute);
    assert(key3@ =~= seq![b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':']);
    let r = meminfo_field(&text, &key3, str_trim, decimal_u64);
    assert(r == Some(2097152u64));
    // A zero is a value.
    let text: [u8; 108] = [b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'0', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'0', b' ', b'k', b'B', b'\n'];
    assert(text@ =~= seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'0', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'0', b' ', b'k', b'B', b'\n']);
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'0', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'0', b' ', b'k', b'B', b'\n'], seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':'], 0) == Some(8211244u64)) by (compute);
    assert(key0@ =~= seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':']);
    let r = meminfo_field(&text, &key0, str_trim, decimal_u64);
    assert(r == Some(8211244u64));
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'0', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'0', b' ', b'k', b'B', b'\n'], seq![b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':'], 0) == Some(8000000u64)) by (compute);
    assert(key1@ =~= seq![b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':']);
    let r = meminfo_field(&text, &key1, str_trim, decimal_u64);
    assert(r == Some(8000000u64));
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'0', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'0', b' ', b'k', b'B', b'\n'], seq![b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':'], 0) == Some(0u64)) by (compute);
    assert(key2@ =~= seq![b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':']);
    let r = meminfo_field(&text, &key2, str_trim, decimal_u64);
    assert(r == Some(0u64));
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'0', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'0', b' ', b'k', b'B', b'\n'], seq![b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':'], 0) == Some(0u64)) by (compute);
    assert(key3@ =~= seq![b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':']);
    let r = meminfo_field(&text, &key3, str_trim, decimal_u64);
    assert(r == Some(0u64));
    // No Balloon line.
    let text: [u8; 81] = [b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b'2', b'1', b'4', b'8', b'3', b'5', b'2', b' ', b'k', b'B', b'\n'];
    assert(text@ =~= seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b'2', b'1', b'4', b'8', b'3', b'5', b'2', b' ', b'k', b'B', b'\n']);
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b'2', b'1', b'4', b'8', b'3', b'5', b'2', b' ', b'k', b'B', b'\n'], seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':'], 0) == Some(8211244u64)) by (compute);
    assert(key0@ =~= seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':']);
    let r = meminfo_field(&text, &key0, str_trim, decimal_u64);
    assert(r == Some(8211244u64));
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b'2', b'1', b'4', b'8', b'3', b'5', b'2', b' ', b'k', b'B', b'\n'], seq![b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':'], 0) == Some(8000000u64)) by (compute);
    assert(key1@ =~= seq![b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':']);
    let r = meminfo_field(&text, &key1, str_trim, decimal_u64);
    assert(r == Some(8000000u64));
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b'2', b'1', b'4', b'8', b'3', b'5', b'2', b' ', b'k', b'B', b'\n'], seq![b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':'], 0) == None::<u64>) by (compute);
    assert(key2@ =~= seq![b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':']);
    let r = meminfo_field(&text, &key2, str_trim, decimal_u64);
    assert(r == None::<u64>);
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n', b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':', b' ', b' ', b' ', b'2', b'1', b'4', b'8', b'3', b'5', b'2', b' ', b'k', b'B', b'\n'], seq![b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':'], 0) == Some(2148352u64)) by (compute);
    assert(key3@ =~= seq![b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':']);
    let r = meminfo_field(&text, &key3, str_trim, decimal_u64);
    assert(r == Some(2148352u64));
    // Neither optional line.
    let text: [u8; 54] = [b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n'];
    assert(text@ =~= seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n']);
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n'], seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':'], 0) == Some(8211244u64)) by (compute);
    assert(key0@ =~= seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':']);
    let r = meminfo_field(&text, &key0, str_trim, decimal_u64);
    assert(r == Some(8211244u64));
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n'], seq![b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':'], 0) == Some(8000000u64)) by (compute);
    assert(key1@ =~= seq![b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':']);
    let r = meminfo_field(&text, &key1, str_trim, decimal_u64);
    assert(r == Some(8000000u64));
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n'], seq![b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':'], 0) == None::<u64>) by (compute);
    assert(key2@ =~= seq![b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':']);
    let r = meminfo_field(&text, &key2, str_trim, decimal_u64);
    assert(r == None::<u64>);
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b' ', b' ', b' ', b' ', b' ', b' ', b'8', b'2', b'1', b'1', b'2', b'4', b'4', b' ', b'k', b'B', b'\n', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b' ', b' ', b'8', b'0', b'0', b'0', b'0', b'0', b'0', b' ', b'k', b'B', b'\n'], seq![b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':'], 0) == None::<u64>) by (compute);
    assert(key3@ =~= seq![b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':']);
    let r = meminfo_field(&text, &key3, str_trim, decimal_u64);
    assert(r == None::<u64>);
    // CRLF, two kB and a '+'; the first Balloon line counts even when it does not read; a key inside a line is not the key.
    let text: [u8; 66] = [b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b'+', b'5', b'k', b'B', b'k', b'B', b'\r', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b'x', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b'7', b' ', b'k', b'B', b'\n', b'X', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b'3', b' ', b'k', b'B', b'\n'];
    assert(text@ =~= seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b'+', b'5', b'k', b'B', b'k', b'B', b'\r', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b'x', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b'7', b' ', b'k', b'B', b'\n', b'X', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b'3', b' ', b'k', b'B', b'\n']);
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b'+', b'5', b'k', b'B', b'k', b'B', b'\r', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b'x', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b'7', b' ', b'k', b'B', b'\n', b'X', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b'3', b' ', b'k', b'B', b'\n'], seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':'], 0) == Some(5u64)) by (compute);
    assert(key0@ =~= seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':']);
    let r = meminfo_field(&text, &key0, str_trim, decimal_u64);
    assert(r == Some(5u64));
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b'+', b'5', b'k', b'B', b'k', b'B', b'\r', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b'x', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b'7', b' ', b'k', b'B', b'\n', b'X', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b'3', b' ', b'k', b'B', b'\n'], seq![b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':'], 0) == None::<u64>) by (compute);
    assert(key1@ =~= seq![b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':']);
    let r = meminfo_field(&text, &key1, str_trim, decimal_u64);
    assert(r == None::<u64>);
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b'+', b'5', b'k', b'B', b'k', b'B', b'\r', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b'x', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b'7', b' ', b'k', b'B', b'\n', b'X', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b'3', b' ', b'k', b'B', b'\n'], seq![b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':'], 0) == None::<u64>) by (compute);
    assert(key2@ =~= seq![b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':']);
    let r = meminfo_field(&text, &key2, str_trim, decimal_u64);
    assert(r == None::<u64>);
    assert(first_field(seq![b'M', b'e', b'm', b'T', b'o', b't', b'a', b'l', b':', b' ', b'+', b'5', b'k', b'B', b'k', b'B', b'\r', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b'x', b' ', b'k', b'B', b'\n', b'B', b'a', b'l', b'l', b'o', b'o', b'n', b':', b' ', b'7', b' ', b'k', b'B', b'\n', b'X', b'M', b'e', b'm', b'A', b'v', b'a', b'i', b'l', b'a', b'b', b'l', b'e', b':', b' ', b'3', b' ', b'k', b'B', b'\n'], seq![b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':'], 0) == None::<u64>) by (compute);
    assert(key3@ =~= seq![b'C', b'o', b'm', b'm', b'i', b't', b't', b'e', b'd', b'_', b'A', b'S', b':']);
    let r = meminfo_field(&text, &key3, str_trim, decimal_u64);
    assert(r == None::<u64>);
    let empty: [u8; 0] = [];
    let r = meminfo_field(&empty, &key0, str_trim, decimal_u64);
    assert(r == None::<u64>);
    let r = str_trim(&empty);
    assert(r@.len() == 0);
    let r = decimal_u64(&empty);
    assert(r == None::<u64>);
}

}
