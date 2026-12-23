use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The UTF-8 bytes of `line` (what `str::as_bytes` returns).
pub open spec fn utf8(line: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(line@)
}

/// The byte length of the Unicode White_Space character (what
/// `char::is_whitespace` tests) whose UTF-8 encoding starts at `i`, or 0:
/// U+0009-U+000D, U+0020, U+0085, U+00A0, U+1680, U+2000-U+200A, U+2028,
/// U+2029, U+202F, U+205F and U+3000.
#[verifier::opaque]
pub open spec fn ws(s: Seq<u8>, i: int) -> int {
    if i < 0 || i >= s.len() {
        0
    } else if (9 <= s[i] <= 13) || s[i] == 32 {
        1
    } else if i + 1 < s.len() && s[i] == 0xc2 && (s[i + 1] == 0x85 || s[i + 1] == 0xa0) {
        2
    } else if i + 2 < s.len() && (
        (s[i] == 0xe1 && s[i + 1] == 0x9a && s[i + 2] == 0x80)
        || (s[i] == 0xe2 && s[i + 1] == 0x80 && ((0x80 <= s[i + 2] <= 0x8a) || s[i + 2] == 0xa8 || s[i + 2] == 0xa9 || s[i + 2] == 0xaf))
        || (s[i] == 0xe2 && s[i + 1] == 0x81 && s[i + 2] == 0x9f)
        || (s[i] == 0xe3 && s[i + 1] == 0x80 && s[i + 2] == 0x80))
    {
        3
    } else {
        0
    }
}

proof fn lemma_ws_fits(s: Seq<u8>, i: int)
    ensures
        0 <= ws(s, i) <= 3,
        ws(s, i) > 0 ==> 0 <= i && i + ws(s, i) <= s.len(),
{
    reveal(ws);
}

/// The first position at or after `i` that is not whitespace.
#[verifier::opaque]
pub open spec fn skip(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if 0 <= i < s.len() && ws(s, i) > 0 {
        if i + ws(s, i) <= s.len() { skip(s, i + ws(s, i)) } else { i }
    } else {
        i
    }
}

/// The end of the field that starts at `i`: the first whitespace or the end.
#[verifier::opaque]
pub open spec fn token_end(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if 0 <= i < s.len() && ws(s, i) == 0 { token_end(s, i + 1) } else { i }
}

/// Where whitespace-separated field `k` starts (the length when absent).
#[verifier::opaque]
pub open spec fn field_start(s: Seq<u8>, k: nat) -> int
    decreases k,
{
    if k == 0 { skip(s, 0) } else { skip(s, token_end(s, field_start(s, (k - 1) as nat))) }
}

pub open spec fn field_end(s: Seq<u8>, k: nat) -> int {
    token_end(s, field_start(s, k))
}

pub open spec fn all_digits(s: Seq<u8>, a: int, e: int) -> bool {
    forall|j: int| a <= j < e ==> 48 <= #[trigger] s[j] <= 57
}

/// The decimal value of the digits in `s[a..e]`.
#[verifier::opaque]
pub open spec fn dec(s: Seq<u8>, a: int, e: int) -> int
    decreases e - a,
{
    if e <= a { 0 } else { dec(s, a, e - 1) * 10 + (s[e - 1] - 48) }
}

/// Where the digits of a field starting at `a` begin: after one `+`.
pub open spec fn digits_start(s: Seq<u8>, a: int) -> int {
    if s[a] == 43 { a + 1 } else { a }
}

/// `str::parse::<u64>` of `s[a..e]`: one optional `+`, then at least one
/// decimal digit and nothing else, with a value that fits.
pub open spec fn number(s: Seq<u8>, a: int, e: int) -> Option<u64> {
    if 0 <= a < e <= s.len() && digits_start(s, a) < e && all_digits(s, digits_start(s, a), e)
        && dec(s, digits_start(s, a), e) <= u64::MAX {
        Some(dec(s, digits_start(s, a), e) as u64)
    } else {
        None
    }
}

/// Field `k` of the line read as a number, or None (absent or not a number).
pub open spec fn field_value(s: Seq<u8>, k: nat) -> Option<u64> {
    number(s, field_start(s, k), field_end(s, k))
}

/// What Docker decides for this first line of uid_map.
pub open spec fn in_user_namespace(s: Seq<u8>) -> bool {
    if s.len() == 0 {
        true
    } else {
        match (field_value(s, 0), field_value(s, 1), field_value(s, 2)) {
            (Some(a), Some(b), Some(c)) => !(a == 0 && b == 0 && c == 4294967295),
            _ => false,
        }
    }
}

/// The loop's state inside field `k` at `i`: the field started before `i`,
/// has no whitespace before `i`, and its digits so far read as `value`.
pub open spec fn reading(s: Seq<u8>, k: nat, i: int, value: u64, any_digit: bool) -> bool {
    let a = field_start(s, k);
    let d = digits_start(s, a);
    &&& 0 <= a < i <= s.len()
    &&& d <= i
    &&& token_end(s, i) == field_end(s, k)
    &&& all_digits(s, d, i)
    &&& value == dec(s, d, i)
    &&& any_digit == (d < i)
}

proof fn lemma_ws_step(s: Seq<u8>, i: int)
    requires
        0 <= i < s.len(),
        ws(s, i) > 0,
    ensures
        skip(s, i) == skip(s, i + ws(s, i)),
        token_end(s, i) == i,
{
    lemma_ws_fits(s, i);
    reveal(skip);
    reveal(token_end);
}

proof fn lemma_byte_step(s: Seq<u8>, i: int)
    requires
        0 <= i < s.len(),
        ws(s, i) == 0,
    ensures
        skip(s, i) == i,
        token_end(s, i) == token_end(s, i + 1),
{
    reveal(skip);
    reveal(token_end);
}

proof fn lemma_at_end(s: Seq<u8>)
    ensures
        skip(s, s.len() as int) == s.len(),
        token_end(s, s.len() as int) == s.len(),
{
    reveal(skip);
    reveal(token_end);
}

proof fn lemma_first_field(s: Seq<u8>)
    ensures
        field_start(s, 0) == skip(s, 0),
{
    reveal(field_start);
}

proof fn lemma_next_field(s: Seq<u8>, k: nat)
    ensures
        field_start(s, k + 1) == skip(s, field_end(s, k)),
{
    reveal(field_start);
}

proof fn lemma_dec_step(s: Seq<u8>, d: int, i: int)
    requires
        d <= i,
    ensures
        dec(s, d, d) == 0,
        dec(s, d, i + 1) == dec(s, d, i) * 10 + (s[i] - 48),
{
    reveal(dec);
}

proof fn lemma_dec_nonneg(s: Seq<u8>, a: int, e: int)
    requires
        all_digits(s, a, e),
    ensures
        dec(s, a, e) >= 0,
    decreases e - a,
{
    reveal(dec);
    if e > a {
        lemma_dec_nonneg(s, a, e - 1);
    }
}

proof fn lemma_dec_grows(s: Seq<u8>, a: int, k: int, e: int)
    requires
        a <= k <= e,
        all_digits(s, a, e),
    ensures
        0 <= dec(s, a, k) <= dec(s, a, e),
    decreases e - k,
{
    reveal(dec);
    if k < e {
        lemma_dec_grows(s, a, k, e - 1);
        lemma_dec_nonneg(s, a, e - 1);
    } else {
        lemma_dec_nonneg(s, a, k);
    }
}

proof fn lemma_token_end_bounds(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
    ensures
        i <= token_end(s, i) <= s.len(),
    decreases s.len() - i,
{
    reveal(token_end);
    if i < s.len() && ws(s, i) == 0 {
        lemma_token_end_bounds(s, i + 1);
    }
}

/// A field that did not read as a number makes the line the first
/// namespace's.
proof fn lemma_bad_field(s: Seq<u8>, k: nat)
    requires
        s.len() > 0,
        k < 3,
        field_value(s, k) is None,
    ensures
        !in_user_namespace(s),
{
}

/// A field absent at the end of the line is not a number.
proof fn lemma_absent(s: Seq<u8>, k: nat)
    requires
        field_start(s, k) == s.len(),
    ensures
        field_value(s, k) is None,
{
}

/// The field being read ends at `e` (whitespace or the end) and reads as
/// `value`; the next field starts after the whitespace at `e`.
proof fn lemma_field_read(s: Seq<u8>, k: nat, e: int, value: u64)
    requires
        reading(s, k, e, value, true),
        token_end(s, e) == e,
    ensures
        field_end(s, k) == e,
        field_value(s, k) == Some(value),
        field_start(s, k + 1) == skip(s, e),
{
    lemma_next_field(s, k);
}

/// A field that holds a byte other than a digit after its sign, or whose
/// digits overflow, is not a number.
proof fn lemma_field_rejected(s: Seq<u8>, k: nat, i: int, value: u64, any_digit: bool)
    requires
        0 <= i < s.len(),
        ws(s, i) == 0,
        reading(s, k, i, value, any_digit) || (field_start(s, k) == i && skip(s, i) == i && s[i] != 43 && value == 0),
        !(48 <= s[i] <= 57) || value * 10 + (s[i] - 48) > u64::MAX,
    ensures
        field_value(s, k) is None,
{
    let a = field_start(s, k);
    let d = digits_start(s, a);
    lemma_byte_step(s, i);
    lemma_token_end_bounds(s, i + 1);
    lemma_dec_step(s, d, i);
    if !reading(s, k, i, value, any_digit) {
        assert(d == i);
        assert(field_end(s, k) == token_end(s, i));
    }
    let e = field_end(s, k);
    assert(d <= i < e);
    if 48 <= s[i] <= 57 && all_digits(s, d, e) {
        lemma_dec_grows(s, d, i + 1, e);
    }
}

fn uid_map_in_user_namespace(first_line: &str) -> (result: bool)
    ensures
        result == in_user_namespace(utf8(first_line)),
{
/* EXECUTABLE_BODY */
}

// Witnesses: every line of the unit test this contract retires, and the
// edges of signs, overflow and Unicode whitespace.
proof fn witness_padded_first()
    ensures
        !in_user_namespace(seq![32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 48u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 48u8, 32u8, 52u8, 50u8, 57u8, 52u8, 57u8, 54u8, 55u8, 50u8, 57u8, 53u8]),
{
    reveal(ws);
    reveal_with_fuel(skip, 2);
    reveal_with_fuel(token_end, 11);
    reveal_with_fuel(field_start, 3);
    reveal_with_fuel(dec, 11);
    let s = seq![32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 48u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 48u8, 32u8, 52u8, 50u8, 57u8, 52u8, 57u8, 54u8, 55u8, 50u8, 57u8, 53u8];
    assert(skip(s, 8) == 9);
    assert(skip(s, 7) == 9);
    assert(skip(s, 6) == 9);
    assert(skip(s, 5) == 9);
    assert(skip(s, 4) == 9);
    assert(skip(s, 3) == 9);
    assert(skip(s, 2) == 9);
    assert(skip(s, 1) == 9);
    assert(skip(s, 0) == 9);
    assert(skip(s, 19) == 20);
    assert(skip(s, 18) == 20);
    assert(skip(s, 17) == 20);
    assert(skip(s, 16) == 20);
    assert(skip(s, 15) == 20);
    assert(skip(s, 14) == 20);
    assert(skip(s, 13) == 20);
    assert(skip(s, 12) == 20);
    assert(skip(s, 11) == 20);
    assert(skip(s, 10) == 20);
    assert(token_end(s, 9) == 10);
    assert(token_end(s, 20) == 21);
    assert(skip(s, 21) == 22);
    assert(field_start(s, 0) == 9);
    assert(field_start(s, 1) == 20);
    assert(field_start(s, 2) == 22);
}

proof fn witness_first()
    ensures
        !in_user_namespace(seq![48u8, 32u8, 48u8, 32u8, 52u8, 50u8, 57u8, 52u8, 57u8, 54u8, 55u8, 50u8, 57u8, 53u8]),
{
    reveal(ws);
    reveal_with_fuel(skip, 3);
    reveal_with_fuel(token_end, 11);
    reveal_with_fuel(field_start, 3);
    reveal_with_fuel(dec, 11);
}

proof fn witness_shifted()
    ensures
        in_user_namespace(seq![48u8, 32u8, 49u8, 54u8, 53u8, 53u8, 51u8, 54u8, 32u8, 54u8, 53u8, 53u8, 51u8, 54u8]),
{
    reveal(ws);
    reveal_with_fuel(skip, 3);
    reveal_with_fuel(token_end, 7);
    reveal_with_fuel(field_start, 3);
    reveal_with_fuel(dec, 7);
}

proof fn witness_one_user()
    ensures
        in_user_namespace(seq![48u8, 32u8, 49u8, 48u8, 48u8, 48u8, 32u8, 49u8]),
{
    reveal(ws);
    reveal_with_fuel(skip, 3);
    reveal_with_fuel(token_end, 5);
    reveal_with_fuel(field_start, 3);
    reveal_with_fuel(dec, 5);
}

proof fn witness_root_only()
    ensures
        in_user_namespace(seq![48u8, 32u8, 48u8, 32u8, 49u8]),
{
    reveal(ws);
    reveal_with_fuel(skip, 3);
    reveal_with_fuel(token_end, 2);
    reveal_with_fuel(field_start, 3);
    reveal_with_fuel(dec, 2);
}

proof fn witness_short_first()
    ensures
        in_user_namespace(seq![48u8, 32u8, 48u8, 32u8, 54u8, 53u8, 53u8, 51u8, 54u8]),
{
    reveal(ws);
    reveal_with_fuel(skip, 3);
    reveal_with_fuel(token_end, 6);
    reveal_with_fuel(field_start, 3);
    reveal_with_fuel(dec, 6);
}

proof fn witness_not_a_map()
    ensures
        !in_user_namespace(seq![110u8, 111u8, 116u8, 32u8, 97u8, 32u8, 109u8, 97u8, 112u8]),
{
    reveal(ws);
    reveal_with_fuel(skip, 3);
    reveal_with_fuel(token_end, 4);
    reveal_with_fuel(field_start, 3);
    reveal_with_fuel(dec, 4);
}

proof fn witness_signed_first()
    ensures
        !in_user_namespace(seq![43u8, 48u8, 32u8, 43u8, 48u8, 32u8, 43u8, 52u8, 50u8, 57u8, 52u8, 57u8, 54u8, 55u8, 50u8, 57u8, 53u8]),
{
    reveal(ws);
    reveal_with_fuel(skip, 3);
    reveal_with_fuel(token_end, 12);
    reveal_with_fuel(field_start, 3);
    reveal_with_fuel(dec, 12);
}

proof fn witness_longer_count()
    ensures
        in_user_namespace(seq![48u8, 32u8, 48u8, 32u8, 52u8, 50u8, 57u8, 52u8, 57u8, 54u8, 55u8, 50u8, 57u8, 54u8]),
{
    reveal(ws);
    reveal_with_fuel(skip, 3);
    reveal_with_fuel(token_end, 11);
    reveal_with_fuel(field_start, 3);
    reveal_with_fuel(dec, 11);
}

proof fn witness_bare_sign()
    ensures
        !in_user_namespace(seq![48u8, 32u8, 48u8, 32u8, 43u8, 32u8, 49u8]),
{
    reveal(ws);
    reveal_with_fuel(skip, 3);
    reveal_with_fuel(token_end, 2);
    reveal_with_fuel(field_start, 3);
    reveal_with_fuel(dec, 2);
}

// The field ends and the value of the 20 digits are spelled out one step each: left to
// unfold them 21 deep on its own, the solver ran out of its resource limit at 30% of the
// default budget on x86-64 Linux.
proof fn witness_overflow()
    ensures
        !in_user_namespace(seq![48u8, 32u8, 48u8, 32u8, 49u8, 56u8, 52u8, 52u8, 54u8, 55u8, 52u8, 52u8, 48u8, 55u8, 51u8, 55u8, 48u8, 57u8, 53u8, 53u8, 49u8, 54u8, 49u8, 54u8]),
{
    reveal(ws);
    reveal_with_fuel(skip, 3);
    reveal(token_end);
    reveal_with_fuel(field_start, 3);
    reveal(dec);
    let s = seq![48u8, 32u8, 48u8, 32u8, 49u8, 56u8, 52u8, 52u8, 54u8, 55u8, 52u8, 52u8, 48u8, 55u8, 51u8, 55u8, 48u8, 57u8, 53u8, 53u8, 49u8, 54u8, 49u8, 54u8];
    assert(token_end(s, 1) == 1);
    assert(token_end(s, 0) == 1);
    assert(token_end(s, 3) == 3);
    assert(token_end(s, 2) == 3);
    assert(field_start(s, 1) == 2);
    assert(field_start(s, 2) == 4);
    assert(token_end(s, 24) == 24);
    assert(token_end(s, 23) == 24);
    assert(token_end(s, 22) == 24);
    assert(token_end(s, 21) == 24);
    assert(token_end(s, 20) == 24);
    assert(token_end(s, 19) == 24);
    assert(token_end(s, 18) == 24);
    assert(token_end(s, 17) == 24);
    assert(token_end(s, 16) == 24);
    assert(token_end(s, 15) == 24);
    assert(token_end(s, 14) == 24);
    assert(token_end(s, 13) == 24);
    assert(token_end(s, 12) == 24);
    assert(token_end(s, 11) == 24);
    assert(token_end(s, 10) == 24);
    assert(token_end(s, 9) == 24);
    assert(token_end(s, 8) == 24);
    assert(token_end(s, 7) == 24);
    assert(token_end(s, 6) == 24);
    assert(token_end(s, 5) == 24);
    assert(token_end(s, 4) == 24);
    assert(dec(s, 4, 4) == 0int);
    assert(dec(s, 4, 5) == 1int);
    assert(dec(s, 4, 6) == 18int);
    assert(dec(s, 4, 7) == 184int);
    assert(dec(s, 4, 8) == 1844int);
    assert(dec(s, 4, 9) == 18446int);
    assert(dec(s, 4, 10) == 184467int);
    assert(dec(s, 4, 11) == 1844674int);
    assert(dec(s, 4, 12) == 18446744int);
    assert(dec(s, 4, 13) == 184467440int);
    assert(dec(s, 4, 14) == 1844674407int);
    assert(dec(s, 4, 15) == 18446744073int);
    assert(dec(s, 4, 16) == 184467440737int);
    assert(dec(s, 4, 17) == 1844674407370int);
    assert(dec(s, 4, 18) == 18446744073709int);
    assert(dec(s, 4, 19) == 184467440737095int);
    assert(dec(s, 4, 20) == 1844674407370955int);
    assert(dec(s, 4, 21) == 18446744073709551int);
    assert(dec(s, 4, 22) == 184467440737095516int);
    assert(dec(s, 4, 23) == 1844674407370955161int);
    assert(dec(s, 4, 24) == 18446744073709551616int);
}

proof fn witness_unicode_space()
    ensures
        in_user_namespace(seq![48u8, 227u8, 128u8, 128u8, 9u8, 48u8, 32u8, 49u8, 32u8, 120u8]),
{
    reveal(ws);
    reveal_with_fuel(skip, 4);
    reveal_with_fuel(token_end, 2);
    reveal_with_fuel(field_start, 3);
    reveal_with_fuel(dec, 2);
}

fn check_padded_first() {
    let r = uid_map_in_user_namespace("         0          0 4294967295");
    proof {
        reveal_strlit("         0          0 4294967295");
        vstd::utf8::is_ascii_chars_encode_utf8("         0          0 4294967295"@);
        assert(utf8("         0          0 4294967295") =~= seq![32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 48u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 32u8, 48u8, 32u8, 52u8, 50u8, 57u8, 52u8, 57u8, 54u8, 55u8, 50u8, 57u8, 53u8]);
        witness_padded_first();
    }
    assert(!r);
}

fn check_first() {
    let r = uid_map_in_user_namespace("0 0 4294967295");
    proof {
        reveal_strlit("0 0 4294967295");
        vstd::utf8::is_ascii_chars_encode_utf8("0 0 4294967295"@);
        assert(utf8("0 0 4294967295") =~= seq![48u8, 32u8, 48u8, 32u8, 52u8, 50u8, 57u8, 52u8, 57u8, 54u8, 55u8, 50u8, 57u8, 53u8]);
        witness_first();
    }
    assert(!r);
}

fn check_shifted() {
    let r = uid_map_in_user_namespace("0 165536 65536");
    proof {
        reveal_strlit("0 165536 65536");
        vstd::utf8::is_ascii_chars_encode_utf8("0 165536 65536"@);
        assert(utf8("0 165536 65536") =~= seq![48u8, 32u8, 49u8, 54u8, 53u8, 53u8, 51u8, 54u8, 32u8, 54u8, 53u8, 53u8, 51u8, 54u8]);
        witness_shifted();
    }
    assert(r);
}

fn check_one_user() {
    let r = uid_map_in_user_namespace("0 1000 1");
    proof {
        reveal_strlit("0 1000 1");
        vstd::utf8::is_ascii_chars_encode_utf8("0 1000 1"@);
        assert(utf8("0 1000 1") =~= seq![48u8, 32u8, 49u8, 48u8, 48u8, 48u8, 32u8, 49u8]);
        witness_one_user();
    }
    assert(r);
}

fn check_root_only() {
    let r = uid_map_in_user_namespace("0 0 1");
    proof {
        reveal_strlit("0 0 1");
        vstd::utf8::is_ascii_chars_encode_utf8("0 0 1"@);
        assert(utf8("0 0 1") =~= seq![48u8, 32u8, 48u8, 32u8, 49u8]);
        witness_root_only();
    }
    assert(r);
}

fn check_short_first() {
    let r = uid_map_in_user_namespace("0 0 65536");
    proof {
        reveal_strlit("0 0 65536");
        vstd::utf8::is_ascii_chars_encode_utf8("0 0 65536"@);
        assert(utf8("0 0 65536") =~= seq![48u8, 32u8, 48u8, 32u8, 54u8, 53u8, 53u8, 51u8, 54u8]);
        witness_short_first();
    }
    assert(r);
}

fn check_not_a_map() {
    let r = uid_map_in_user_namespace("not a map");
    proof {
        reveal_strlit("not a map");
        vstd::utf8::is_ascii_chars_encode_utf8("not a map"@);
        assert(utf8("not a map") =~= seq![110u8, 111u8, 116u8, 32u8, 97u8, 32u8, 109u8, 97u8, 112u8]);
        witness_not_a_map();
    }
    assert(!r);
}

fn check_signed_first() {
    let r = uid_map_in_user_namespace("+0 +0 +4294967295");
    proof {
        reveal_strlit("+0 +0 +4294967295");
        vstd::utf8::is_ascii_chars_encode_utf8("+0 +0 +4294967295"@);
        assert(utf8("+0 +0 +4294967295") =~= seq![43u8, 48u8, 32u8, 43u8, 48u8, 32u8, 43u8, 52u8, 50u8, 57u8, 52u8, 57u8, 54u8, 55u8, 50u8, 57u8, 53u8]);
        witness_signed_first();
    }
    assert(!r);
}

fn check_longer_count() {
    let r = uid_map_in_user_namespace("0 0 4294967296");
    proof {
        reveal_strlit("0 0 4294967296");
        vstd::utf8::is_ascii_chars_encode_utf8("0 0 4294967296"@);
        assert(utf8("0 0 4294967296") =~= seq![48u8, 32u8, 48u8, 32u8, 52u8, 50u8, 57u8, 52u8, 57u8, 54u8, 55u8, 50u8, 57u8, 54u8]);
        witness_longer_count();
    }
    assert(r);
}

fn check_bare_sign() {
    let r = uid_map_in_user_namespace("0 0 + 1");
    proof {
        reveal_strlit("0 0 + 1");
        vstd::utf8::is_ascii_chars_encode_utf8("0 0 + 1"@);
        assert(utf8("0 0 + 1") =~= seq![48u8, 32u8, 48u8, 32u8, 43u8, 32u8, 49u8]);
        witness_bare_sign();
    }
    assert(!r);
}

fn check_overflow() {
    let r = uid_map_in_user_namespace("0 0 18446744073709551616");
    proof {
        reveal_strlit("0 0 18446744073709551616");
        vstd::utf8::is_ascii_chars_encode_utf8("0 0 18446744073709551616"@);
        assert(utf8("0 0 18446744073709551616") =~= seq![48u8, 32u8, 48u8, 32u8, 49u8, 56u8, 52u8, 52u8, 54u8, 55u8, 52u8, 52u8, 48u8, 55u8, 51u8, 55u8, 48u8, 57u8, 53u8, 53u8, 49u8, 54u8, 49u8, 54u8]);
        witness_overflow();
    }
    assert(!r);
}

fn main() {
    let r = uid_map_in_user_namespace("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(r);
    check_padded_first();
    check_first();
    check_shifted();
    check_one_user();
    check_root_only();
    check_short_first();
    check_not_a_map();
    check_signed_first();
    check_longer_count();
    check_bare_sign();
    check_overflow();
}

}
