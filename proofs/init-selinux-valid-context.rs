use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `raw` (what `str::as_bytes` returns).
spec fn utf8(raw: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(raw@)
}

// The first index in lo..hi holding `c`, or hi when there is none: where
// `split_once(c)` and `split(c)` cut.
spec fn find(s: Seq<u8>, c: u8, lo: int, hi: int) -> int
    decreases hi - lo,
{
    if lo >= hi {
        hi
    } else if s[lo] == c {
        lo
    } else {
        find(s, c, lo + 1, hi)
    }
}

spec fn digit(b: u8) -> bool {
    b'0' <= b <= b'9'
}

spec fn digits(s: Seq<u8>, lo: int, hi: int) -> bool {
    forall|i: int| lo <= i < hi ==> #[trigger] digit(s[i])
}

// The decimal value of s[lo..hi].
spec fn value(s: Seq<u8>, lo: int, hi: int) -> int
    decreases hi - lo,
{
    if hi <= lo {
        0
    } else {
        value(s, lo, hi - 1) * 10 + (s[hi - 1] as int - 48)
    }
}

spec fn pow10(k: int) -> int
    decreases k,
{
    if k <= 0 {
        1
    } else {
        10 * pow10(k - 1)
    }
}

// An identifier byte: an ASCII letter or digit, '.', '_' or '-'.
spec fn ident_byte(b: u8) -> bool {
    (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || (b'0' <= b <= b'9') || b == b'.' || b == b'_' || b == b'-'
}

// valid_ident: 1 to 128 identifier bytes.
spec fn ident_ok(s: Seq<u8>, lo: int, hi: int) -> bool {
    1 <= hi - lo <= 128 && forall|i: int| lo <= i < hi ==> #[trigger] ident_byte(s[i])
}

// parse_one: 'c' then 1 to 4 digits with a value below 1024.
spec fn cat_num(s: Seq<u8>, lo: int, hi: int) -> Option<int> {
    if 2 <= hi - lo <= 5 && s[lo] == b'c' && digits(s, lo + 1, hi) && value(s, lo + 1, hi) < 1024 {
        Some(value(s, lo + 1, hi))
    } else {
        None
    }
}

// valid_cat: one category, or `lo.hi` (split at the first '.') with lo <= hi.
spec fn cat_ok(s: Seq<u8>, lo: int, hi: int) -> bool {
    let d = find(s, b'.', lo, hi);
    if d == hi {
        cat_num(s, lo, hi) is Some
    } else {
        match (cat_num(s, lo, d), cat_num(s, d + 1, hi)) {
            (Some(a), Some(z)) => a <= z,
            _ => false,
        }
    }
}

// Where a piece of `s[lo..].split(',')` starts.
spec fn seg_start(s: Seq<u8>, lo: int, p: int) -> bool {
    p == lo || (p > lo && s[p - 1] == b',')
}

// `s[lo..hi].split(',').all(valid_cat)`: every piece, up to the next ',' or hi.
spec fn cats_ok(s: Seq<u8>, lo: int, hi: int) -> bool {
    forall|p: int| lo <= p <= hi && #[trigger] seg_start(s, lo, p) ==> cat_ok(s, p, find(s, b',', p, hi))
}

// valid_mls_half: 's' and 1 to 5 digits up to the first ':', then, after a ':', categories.
spec fn half_ok(s: Seq<u8>, lo: int, hi: int) -> bool {
    let c = find(s, b':', lo, hi);
    2 <= c - lo <= 6 && s[lo] == b's' && digits(s, lo + 1, c) && (c == hi || cats_ok(s, c + 1, hi))
}

// valid_level: 1 to 128 bytes, one half or two split at the first '-' with no second one.
spec fn level_ok(s: Seq<u8>, lo: int, hi: int) -> bool {
    &&& 1 <= hi - lo <= 128
    &&& {
        let d = find(s, b'-', lo, hi);
        if d == hi {
            half_ok(s, lo, hi)
        } else {
            find(s, b'-', d + 1, hi) == hi && half_ok(s, lo, d) && half_ok(s, d + 1, hi)
        }
    }
}

// The three ':' that `splitn(4, ':')` cuts at.
spec fn colon1(s: Seq<u8>) -> int {
    find(s, b':', 0, s.len() as int)
}

spec fn colon2(s: Seq<u8>) -> int {
    find(s, b':', colon1(s) + 1, s.len() as int)
}

spec fn colon3(s: Seq<u8>) -> int {
    find(s, b':', colon2(s) + 1, s.len() as int)
}

// valid_context: 1 to 255 bytes, four fields, user, role and type identifiers, then a level.
spec fn context_ok(s: Seq<u8>) -> bool {
    &&& 1 <= s.len() <= 255
    &&& colon1(s) < s.len() && colon2(s) < s.len() && colon3(s) < s.len()
    &&& ident_ok(s, 0, colon1(s))
    &&& ident_ok(s, colon1(s) + 1, colon2(s))
    &&& ident_ok(s, colon2(s) + 1, colon3(s))
    &&& level_ok(s, colon3(s) + 1, s.len() as int)
}

// Where field f (user 0, role 1, type 2, level 3) starts, and where the first three end.
spec fn fstart(s: Seq<u8>, f: int) -> int {
    if f == 0 {
        0
    } else if f == 1 {
        colon1(s) + 1
    } else if f == 2 {
        colon2(s) + 1
    } else {
        colon3(s) + 1
    }
}

spec fn fend(s: Seq<u8>, f: int) -> int {
    find(s, b':', fstart(s, f), s.len() as int)
}

proof fn lemma_pow10_small(k: int)
    requires
        0 <= k <= 3,
    ensures
        pow10(k) <= 1000,
{
    reveal_with_fuel(pow10, 4);
}

proof fn lemma_context(s: Seq<u8>)
    ensures
        context_ok(s) == (1 <= s.len() <= 255
            && (forall|f: int| 0 <= f < 3 ==> #[trigger] fend(s, f) < s.len() && ident_ok(s, fstart(s, f), fend(s, f)))
            && level_ok(s, fstart(s, 3), s.len() as int)),
{
    assert(fend(s, 0) == colon1(s));
    assert(fend(s, 1) == colon2(s));
    assert(fend(s, 2) == colon3(s));
    assert(fstart(s, 3) == colon3(s) + 1);
}

#[verifier::loop_isolation(false)]
#[verifier::rlimit(60)]
fn valid_context(raw: &str) -> (result: bool)
    ensures
        result == context_ok(utf8(raw)),
{
/* EXECUTABLE_BODY */
}

// "u:r:t:s0": the shortest label with all four fields.
proof fn witness_shortest(s: Seq<u8>)
    requires
        s == seq![b'u', b':', b'r', b':', b't', b':', b's', b'0'],
    ensures
        context_ok(s),
{
    reveal_with_fuel(find, 4);
    assert(colon1(s) == 1);
    assert(colon2(s) == 3);
    assert(colon3(s) == 5);
    assert(find(s, b'-', 6, 8) == 8);
    assert(find(s, b':', 6, 8) == 8);
    assert(half_ok(s, 6, 8));
}

// "u:r:t:s0-s1:c0.c3,c9": a range, a category range and a list.
proof fn witness_range(s: Seq<u8>)
    requires
        s == seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b'-', b's', b'1', b':', b'c', b'0', b'.', b'c', b'3', b',', b'c', b'9'],
    ensures
        context_ok(s),
{
    reveal_with_fuel(find, 12);
    reveal_with_fuel(value, 3);
    assert(colon1(s) == 1);
    assert(colon2(s) == 3);
    assert(colon3(s) == 5);
    assert(find(s, b'-', 6, 20) == 8);
    assert(find(s, b'-', 9, 20) == 20);
    assert(find(s, b':', 6, 8) == 8);
    assert(half_ok(s, 6, 8));
    assert(find(s, b':', 9, 20) == 11);
    assert(find(s, b',', 12, 20) == 17);
    assert(find(s, b',', 18, 20) == 20);
    assert(find(s, b'.', 12, 17) == 14);
    assert(find(s, b'.', 18, 20) == 20);
    assert(cat_num(s, 12, 14) == Some(0int));
    assert(cat_num(s, 15, 17) == Some(3int));
    assert(cat_ok(s, 12, 17));
    assert(cat_ok(s, 18, 20));
    assert forall|p: int| 12 <= p <= 20 && #[trigger] seg_start(s, 12, p) implies cat_ok(s, p, find(s, b',', p, 20)) by {
        if p != 12 && p != 18 {
            assert(s[p - 1] != b',');
        }
    }
    assert(cats_ok(s, 12, 20));
    assert(half_ok(s, 9, 20));
}

// "u:r:t": three fields.
proof fn witness_three_fields(s: Seq<u8>)
    requires
        s == seq![b'u', b':', b'r', b':', b't'],
    ensures
        !context_ok(s),
{
    reveal_with_fuel(find, 4);
    assert(colon1(s) == 1);
    assert(colon2(s) == 3);
    assert(colon3(s) == 5);
}

// "u:r:t:s0:c1024": a category of 1024.
proof fn witness_category_too_large(s: Seq<u8>)
    requires
        s == seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b':', b'c', b'1', b'0', b'2', b'4'],
    ensures
        !context_ok(s),
{
    reveal_with_fuel(find, 10);
    reveal_with_fuel(value, 5);
    assert(colon3(s) == 5);
    assert(find(s, b'-', 6, 14) == 14);
    assert(find(s, b':', 6, 14) == 8);
    assert(find(s, b',', 9, 14) == 14);
    assert(find(s, b'.', 9, 14) == 14);
    assert(value(s, 10, 14) == 1024);
    assert(seg_start(s, 9, 9));
    assert(!cat_ok(s, 9, 14));
}

// "u:r:t:s0:c1023": the largest category.
proof fn witness_largest_category(s: Seq<u8>)
    requires
        s == seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b':', b'c', b'1', b'0', b'2', b'3'],
    ensures
        context_ok(s),
{
    reveal_with_fuel(find, 10);
    reveal_with_fuel(value, 5);
    assert(colon1(s) == 1);
    assert(colon2(s) == 3);
    assert(colon3(s) == 5);
    assert(find(s, b'-', 6, 14) == 14);
    assert(find(s, b':', 6, 14) == 8);
    assert(find(s, b',', 9, 14) == 14);
    assert(find(s, b'.', 9, 14) == 14);
    assert(value(s, 10, 14) == 1023);
    assert(cat_ok(s, 9, 14));
    assert forall|p: int| 9 <= p <= 14 && #[trigger] seg_start(s, 9, p) implies cat_ok(s, p, find(s, b',', p, 14)) by {
        if p != 9 {
            assert(s[p - 1] != b',');
        }
    }
    assert(half_ok(s, 6, 14));
}

// "u:r:t:s0:c3.c2": a descending category range.
proof fn witness_descending(s: Seq<u8>)
    requires
        s == seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b':', b'c', b'3', b'.', b'c', b'2'],
    ensures
        !context_ok(s),
{
    reveal_with_fuel(find, 10);
    reveal_with_fuel(value, 2);
    assert(colon3(s) == 5);
    assert(find(s, b'-', 6, 14) == 14);
    assert(find(s, b':', 6, 14) == 8);
    assert(find(s, b',', 9, 14) == 14);
    assert(find(s, b'.', 9, 14) == 11);
    assert(cat_num(s, 9, 11) == Some(3int));
    assert(cat_num(s, 12, 14) == Some(2int));
    assert(seg_start(s, 9, 9));
    assert(!cat_ok(s, 9, 14));
}

// "u:r:t:s0:c1,": a trailing ','.
proof fn witness_trailing_comma(s: Seq<u8>)
    requires
        s == seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b':', b'c', b'1', b','],
    ensures
        !context_ok(s),
{
    reveal_with_fuel(find, 8);
    assert(colon3(s) == 5);
    assert(find(s, b'-', 6, 12) == 12);
    assert(find(s, b':', 6, 12) == 8);
    assert(find(s, b',', 12, 12) == 12);
    assert(seg_start(s, 9, 12));
    assert(!cat_ok(s, 12, 12));
}

// "u:r:t:s0-s0-s0": a second '-'.
proof fn witness_two_dashes(s: Seq<u8>)
    requires
        s == seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b'-', b's', b'0', b'-', b's', b'0'],
    ensures
        !context_ok(s),
{
    reveal_with_fuel(find, 4);
    assert(colon3(s) == 5);
    assert(find(s, b'-', 6, 14) == 8);
    assert(find(s, b'-', 9, 14) == 11);
}

// "u:r:t\":s0": a quote in the type.
proof fn witness_quote(s: Seq<u8>)
    requires
        s == seq![b'u', b':', b'r', b':', b't', b'"', b':', b's', b'0'],
    ensures
        !context_ok(s),
{
    reveal_with_fuel(find, 4);
    assert(colon2(s) == 3);
    assert(colon3(s) == 6);
    assert(!ident_byte(s[5]));
}

// The witnesses get a prover of their own: checked after a rejected body in the same solver,
// they ran out of its resource limit at 30% of the default budget on x86-64 Linux.
#[verifier::spinoff_prover]
fn main() {
    proof {
        witness_shortest(seq![b'u', b':', b'r', b':', b't', b':', b's', b'0']);
        witness_range(seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b'-', b's', b'1', b':', b'c', b'0', b'.', b'c', b'3', b',', b'c', b'9']);
        witness_three_fields(seq![b'u', b':', b'r', b':', b't']);
        witness_category_too_large(seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b':', b'c', b'1', b'0', b'2', b'4']);
        witness_largest_category(seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b':', b'c', b'1', b'0', b'2', b'3']);
        witness_descending(seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b':', b'c', b'3', b'.', b'c', b'2']);
        witness_trailing_comma(seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b':', b'c', b'1', b',']);
        witness_two_dashes(seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b'-', b's', b'0', b'-', b's', b'0']);
        witness_quote(seq![b'u', b':', b'r', b':', b't', b'"', b':', b's', b'0']);
    }
    let empty = valid_context("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let shortest = valid_context("u:r:t:s0");
    proof {
        reveal_strlit("u:r:t:s0");
        vstd::utf8::is_ascii_chars_encode_utf8("u:r:t:s0"@);
        assert(utf8("u:r:t:s0") =~= seq![b'u', b':', b'r', b':', b't', b':', b's', b'0']);
    }
    assert(shortest);
    let range = valid_context("u:r:t:s0-s1:c0.c3,c9");
    proof {
        reveal_strlit("u:r:t:s0-s1:c0.c3,c9");
        vstd::utf8::is_ascii_chars_encode_utf8("u:r:t:s0-s1:c0.c3,c9"@);
        assert(utf8("u:r:t:s0-s1:c0.c3,c9") =~= seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b'-', b's', b'1', b':', b'c', b'0', b'.', b'c', b'3', b',', b'c', b'9']);
    }
    assert(range);
    let three = valid_context("u:r:t");
    proof {
        reveal_strlit("u:r:t");
        vstd::utf8::is_ascii_chars_encode_utf8("u:r:t"@);
        assert(utf8("u:r:t") =~= seq![b'u', b':', b'r', b':', b't']);
    }
    assert(!three);
    let too_large = valid_context("u:r:t:s0:c1024");
    proof {
        reveal_strlit("u:r:t:s0:c1024");
        vstd::utf8::is_ascii_chars_encode_utf8("u:r:t:s0:c1024"@);
        assert(utf8("u:r:t:s0:c1024") =~= seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b':', b'c', b'1', b'0', b'2', b'4']);
    }
    assert(!too_large);
    let largest = valid_context("u:r:t:s0:c1023");
    proof {
        reveal_strlit("u:r:t:s0:c1023");
        vstd::utf8::is_ascii_chars_encode_utf8("u:r:t:s0:c1023"@);
        assert(utf8("u:r:t:s0:c1023") =~= seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b':', b'c', b'1', b'0', b'2', b'3']);
    }
    assert(largest);
    let descending = valid_context("u:r:t:s0:c3.c2");
    proof {
        reveal_strlit("u:r:t:s0:c3.c2");
        vstd::utf8::is_ascii_chars_encode_utf8("u:r:t:s0:c3.c2"@);
        assert(utf8("u:r:t:s0:c3.c2") =~= seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b':', b'c', b'3', b'.', b'c', b'2']);
    }
    assert(!descending);
    let trailing = valid_context("u:r:t:s0:c1,");
    proof {
        reveal_strlit("u:r:t:s0:c1,");
        vstd::utf8::is_ascii_chars_encode_utf8("u:r:t:s0:c1,"@);
        assert(utf8("u:r:t:s0:c1,") =~= seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b':', b'c', b'1', b',']);
    }
    assert(!trailing);
    let dashes = valid_context("u:r:t:s0-s0-s0");
    proof {
        reveal_strlit("u:r:t:s0-s0-s0");
        vstd::utf8::is_ascii_chars_encode_utf8("u:r:t:s0-s0-s0"@);
        assert(utf8("u:r:t:s0-s0-s0") =~= seq![b'u', b':', b'r', b':', b't', b':', b's', b'0', b'-', b's', b'0', b'-', b's', b'0']);
    }
    assert(!dashes);
    let quote = valid_context("u:r:t\":s0");
    proof {
        reveal_strlit("u:r:t\":s0");
        vstd::utf8::is_ascii_chars_encode_utf8("u:r:t\":s0"@);
        assert(utf8("u:r:t\":s0") =~= seq![b'u', b':', b'r', b':', b't', b'"', b':', b's', b'0']);
    }
    assert(!quote);
}

}
