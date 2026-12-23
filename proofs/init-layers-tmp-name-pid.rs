use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `name` (what `str::as_bytes` returns).
spec fn utf8(name: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(name@)
}

// The name starts with ".tmp-".
spec fn tmp_prefix(b: Seq<u8>) -> bool {
    b.len() >= 5 && b[0] == b'.' && b[1] == b't' && b[2] == b'm' && b[3] == b'p' && b[4] == b'-'
}

// The name starts with ".tmp-mark-".
spec fn mark_prefix(b: Seq<u8>) -> bool {
    tmp_prefix(b) && b.len() >= 10 && b[5] == b'm' && b[6] == b'a' && b[7] == b'r' && b[8] == b'k' && b[9] == b'-'
}

spec fn dash_free(b: Seq<u8>, s: int, e: int) -> bool {
    forall|k: int| s <= k < e ==> #[trigger] b[k] != b'-'
}

// [s, e) is the text the pid is parsed from: for ".tmp-mark-" what follows
// the last '-' of the rest (`rsplit_once('-')`), else the second
// '-'-separated field after ".tmp-" (`split('-')`, then `next()` twice).
spec fn pid_field(b: Seq<u8>, s: int, e: int) -> bool {
    if mark_prefix(b) {
        10 < s <= b.len() && e == b.len() && b[s - 1] == b'-' && dash_free(b, s, e)
    } else {
        tmp_prefix(b) && 5 < s <= e <= b.len() && b[s - 1] == b'-' && dash_free(b, 5, s - 1)
            && dash_free(b, s, e) && (e == b.len() || b[e] == b'-')
    }
}

// No such text: not ".tmp-", or a rest without any '-'.
spec fn no_pid_field(b: Seq<u8>) -> bool {
    !tmp_prefix(b)
        || (mark_prefix(b) && dash_free(b, 10, b.len() as int))
        || (!mark_prefix(b) && dash_free(b, 5, b.len() as int))
}

spec fn is_digit(c: u8) -> bool {
    b'0' <= c <= b'9'
}

spec fn digits(b: Seq<u8>, s: int, e: int) -> bool {
    forall|k: int| s <= k < e ==> is_digit(#[trigger] b[k])
}

spec fn decimal(b: Seq<u8>, s: int, e: int) -> int
    decreases e - s,
{
    if e <= s { 0 } else { decimal(b, s, e - 1) * 10 + (b[e - 1] - b'0') }
}

// Where the digits start: after one leading '+'.
spec fn digits_start(b: Seq<u8>, s: int, e: int) -> int {
    if s < e && b[s] == b'+' { s + 1 } else { s }
}

// `str::parse::<i32>` of a text holding no '-': an optional '+', then one or
// more ASCII digits and nothing else, at most i32::MAX.
spec fn parse_i32(b: Seq<u8>, s: int, e: int) -> Option<int> {
    let d = digits_start(b, s, e);
    if d < e && digits(b, d, e) && decimal(b, d, e) <= 0x7fff_ffff { Some(decimal(b, d, e)) } else { None }
}

// Only a pid above 1 that is not ours.
spec fn owner(p: Option<int>, my_pid: i32) -> Option<i32> {
    match p {
        Some(v) => if v > 1 && v != my_pid { Some(v as i32) } else { None },
        None => None,
    }
}

proof fn lemma_decimal_nonneg(b: Seq<u8>, d: int, e: int)
    requires
        digits(b, d, e),
    ensures
        decimal(b, d, e) >= 0,
    decreases e - d,
{
    if e > d {
        lemma_decimal_nonneg(b, d, e - 1);
    }
}

// More digits never make the number smaller.
proof fn lemma_decimal_grows(b: Seq<u8>, d: int, m: int, e: int)
    requires
        d <= m <= e,
        digits(b, d, e),
    ensures
        decimal(b, d, m) <= decimal(b, d, e),
    decreases e - m,
{
    if m < e {
        lemma_decimal_grows(b, d, m, e - 1);
        lemma_decimal_nonneg(b, d, e - 1);
    }
}

fn tmp_name_pid(name: &str, my_pid: i32) -> (result: Option<i32>)
    ensures
        no_pid_field(utf8(name)) ==> result is None,
        forall|s: int, e: int| #[trigger] pid_field(utf8(name), s, e) ==> result == owner(parse_i32(utf8(name), s, e), my_pid),
        no_pid_field(utf8(name)) || exists|s: int, e: int| #[trigger] pid_field(utf8(name), s, e),
        result matches Some(pid) ==> pid > 1 && pid != my_pid,
{
/* EXECUTABLE_BODY */
}

fn witness_mark() {
    let mark = tmp_name_pid(".tmp-mark-a-b-123", 7);
    proof {
        reveal_strlit(".tmp-mark-a-b-123");
        vstd::utf8::is_ascii_chars_encode_utf8(".tmp-mark-a-b-123"@);
        let b = utf8(".tmp-mark-a-b-123");
        assert(pid_field(b, 14, 17));
        reveal_with_fuel(decimal, 4);
        assert(parse_i32(b, 14, 17) == Some(123int));
    }
    assert(mark == Some(123i32));
}

fn witness_unpack() {
    let unpack = tmp_name_pid(".tmp-ab-42-0001", 7);
    proof {
        reveal_strlit(".tmp-ab-42-0001");
        vstd::utf8::is_ascii_chars_encode_utf8(".tmp-ab-42-0001"@);
        let b = utf8(".tmp-ab-42-0001");
        assert(pid_field(b, 8, 10));
        reveal_with_fuel(decimal, 3);
        assert(parse_i32(b, 8, 10) == Some(42int));
    }
    assert(unpack == Some(42i32));
}

fn witness_plus() {
    let plus = tmp_name_pid(".tmp-ab-+5-0001", 7);
    proof {
        reveal_strlit(".tmp-ab-+5-0001");
        vstd::utf8::is_ascii_chars_encode_utf8(".tmp-ab-+5-0001"@);
        let b = utf8(".tmp-ab-+5-0001");
        assert(pid_field(b, 8, 10));
        reveal_with_fuel(decimal, 2);
        assert(parse_i32(b, 8, 10) == Some(5int));
    }
    assert(plus == Some(5i32));
}

fn witness_largest() {
    let largest = tmp_name_pid(".tmp-ab-2147483647", 7);
    proof {
        reveal_strlit(".tmp-ab-2147483647");
        vstd::utf8::is_ascii_chars_encode_utf8(".tmp-ab-2147483647"@);
        let b = utf8(".tmp-ab-2147483647");
        assert(pid_field(b, 8, 18));
        reveal_with_fuel(decimal, 11);
        assert(parse_i32(b, 8, 18) == Some(2147483647int));
    }
    assert(largest == Some(2147483647i32));
}

fn witness_overflow() {
    let overflow = tmp_name_pid(".tmp-ab-2147483648", 7);
    proof {
        reveal_strlit(".tmp-ab-2147483648");
        vstd::utf8::is_ascii_chars_encode_utf8(".tmp-ab-2147483648"@);
        let b = utf8(".tmp-ab-2147483648");
        assert(pid_field(b, 8, 18));
        reveal_with_fuel(decimal, 11);
        assert(parse_i32(b, 8, 18) is None);
    }
    assert(overflow is None);
}

fn witness_init() {
    let init = tmp_name_pid(".tmp-ab-1-0001", 7);
    proof {
        reveal_strlit(".tmp-ab-1-0001");
        vstd::utf8::is_ascii_chars_encode_utf8(".tmp-ab-1-0001"@);
        let b = utf8(".tmp-ab-1-0001");
        assert(pid_field(b, 8, 9));
        reveal_with_fuel(decimal, 2);
        assert(parse_i32(b, 8, 9) == Some(1int));
    }
    assert(init is None);
}

fn witness_own() {
    let own = tmp_name_pid(".tmp-ab-7-0001", 7);
    proof {
        reveal_strlit(".tmp-ab-7-0001");
        vstd::utf8::is_ascii_chars_encode_utf8(".tmp-ab-7-0001"@);
        let b = utf8(".tmp-ab-7-0001");
        assert(pid_field(b, 8, 9));
        reveal_with_fuel(decimal, 2);
        assert(parse_i32(b, 8, 9) == Some(7int));
    }
    assert(own is None);
}

fn witness_empty_field() {
    let empty_field = tmp_name_pid(".tmp-ab--0001", 7);
    proof {
        reveal_strlit(".tmp-ab--0001");
        vstd::utf8::is_ascii_chars_encode_utf8(".tmp-ab--0001"@);
        let b = utf8(".tmp-ab--0001");
        assert(pid_field(b, 8, 8));
    }
    assert(empty_field is None);
}

fn witness_no_dash() {
    let no_dash = tmp_name_pid(".tmp-ab", 7);
    proof {
        reveal_strlit(".tmp-ab");
        vstd::utf8::is_ascii_chars_encode_utf8(".tmp-ab"@);
        assert(no_pid_field(utf8(".tmp-ab")));
    }
    assert(no_dash is None);
}

fn witness_mark_no_dash() {
    let mark_no_dash = tmp_name_pid(".tmp-mark-123", 7);
    proof {
        reveal_strlit(".tmp-mark-123");
        vstd::utf8::is_ascii_chars_encode_utf8(".tmp-mark-123"@);
        assert(no_pid_field(utf8(".tmp-mark-123")));
    }
    assert(mark_no_dash is None);
}

fn witness_other() {
    let other = tmp_name_pid(".stale-ab-42", 7);
    proof {
        reveal_strlit(".stale-ab-42");
        vstd::utf8::is_ascii_chars_encode_utf8(".stale-ab-42"@);
        assert(!tmp_prefix(utf8(".stale-ab-42")));
    }
    assert(other is None);
}

fn main() {
    witness_mark();
    witness_unpack();
    witness_plus();
    witness_largest();
    witness_overflow();
    witness_init();
    witness_own();
    witness_empty_field();
    witness_no_dash();
    witness_mark_no_dash();
    witness_other();
    let refused = tmp_name_pid("", 7);
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
        assert(!tmp_prefix(utf8("")));
    }
    assert(refused is None);
}

}
