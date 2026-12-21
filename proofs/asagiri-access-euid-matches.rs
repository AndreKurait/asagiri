use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// A line starts at `q`: at 0 or just after a line feed.
spec fn line_start(s: Seq<u8>, q: int) -> bool {
    q == 0 || (0 < q <= s.len() && s[q - 1] == 10u8)
}

// `Uid:` is at `q`.
spec fn uid_at(s: Seq<u8>, q: int) -> bool {
    0 <= q && q + 4 <= s.len() && s[q] == 85u8 && s[q + 1] == 105u8 && s[q + 2] == 100u8 && s[q + 3] == 58u8
}

// `p` starts the first line that begins with `Uid:`.
spec fn first_uid(s: Seq<u8>, p: int) -> bool {
    line_start(s, p) && uid_at(s, p) && forall|q: int| 0 <= q < p ==> !(#[trigger] line_start(s, q) && uid_at(s, q))
}

// The line holding `a` ends at `e`: the next line feed, or the end.
spec fn eol(s: Seq<u8>, a: int, e: int) -> bool {
    0 <= a <= e <= s.len() && (forall|k: int| a <= k < e ==> #[trigger] s[k] != 10u8) && (e == s.len() || s[e] == 10u8)
}

// The length of the UTF-8 encoding of a `char::is_whitespace` character at
// `i`, inside the line ending at `e`, or 0: U+0009..U+000D and U+0020 (one
// byte), U+0085 and U+00A0 (two), U+1680, U+2000..U+200A, U+2028, U+2029,
// U+202F, U+205F and U+3000 (three).
spec fn white(s: Seq<u8>, i: int, e: int) -> int {
    if !(0 <= i < e && e <= s.len()) {
        0
    } else if (9u8 <= s[i] && s[i] <= 13u8) || s[i] == 32u8 {
        1
    } else if s[i] == 0xc2u8 && i + 1 < e && (s[i + 1] == 0x85u8 || s[i + 1] == 0xa0u8) {
        2
    } else if i + 2 < e && ((s[i] == 0xe1u8 && s[i + 1] == 0x9au8 && s[i + 2] == 0x80u8)
        || (s[i] == 0xe2u8 && s[i + 1] == 0x80u8 && ((0x80u8 <= s[i + 2] && s[i + 2] <= 0x8au8) || s[i + 2] == 0xa8u8 || s[i + 2] == 0xa9u8 || s[i + 2] == 0xafu8))
        || (s[i] == 0xe2u8 && s[i + 1] == 0x81u8 && s[i + 2] == 0x9fu8)
        || (s[i] == 0xe3u8 && s[i + 1] == 0x80u8 && s[i + 2] == 0x80u8)) {
        3
    } else {
        0
    }
}

// Past the white space from `i` (as `split_whitespace` skips it).
spec fn skip_space(s: Seq<u8>, i: int, e: int) -> int
    decreases e - i,
{
    if 0 <= i < e && e <= s.len() && white(s, i, e) > 0 {
        skip_space(s, i + white(s, i, e), e)
    } else {
        i
    }
}

// Past the word from `i`: up to the next white space or the end.
spec fn skip_word(s: Seq<u8>, i: int, e: int) -> int
    decreases e - i,
{
    if 0 <= i < e && e <= s.len() && white(s, i, e) == 0 {
        skip_word(s, i + 1, e)
    } else {
        i
    }
}

// Where the first word of [a, e) starts and ends, and where the second
// starts and ends.
spec fn w1(s: Seq<u8>, a: int, e: int) -> int { skip_space(s, a, e) }
spec fn w1e(s: Seq<u8>, a: int, e: int) -> int { skip_word(s, w1(s, a, e), e) }
spec fn w2(s: Seq<u8>, a: int, e: int) -> int { skip_space(s, w1e(s, a, e), e) }
spec fn w2e(s: Seq<u8>, a: int, e: int) -> int { skip_word(s, w2(s, a, e), e) }

// [lo, hi) holds ASCII digits only.
spec fn digits(s: Seq<u8>, lo: int, hi: int) -> bool {
    forall|k: int| lo <= k < hi ==> 48u8 <= #[trigger] s[k] && s[k] <= 57u8
}

// The decimal value of [lo, hi).
spec fn num(s: Seq<u8>, lo: int, hi: int) -> int
    decreases hi - lo,
{
    if hi <= lo {
        0
    } else {
        num(s, lo, hi - 1) * 10 + (s[hi - 1] - 48u8)
    }
}

// Where the digits of the word starting at `lo` start: after one `+`.
spec fn digits_from(s: Seq<u8>, lo: int) -> int {
    if s[lo] == 43u8 { lo + 1 } else { lo }
}

// [lo, hi) reads as `want` with `str::parse::<u32>`: an optional `+`, then
// one or more ASCII digits whose value is `want`.
spec fn number_is(s: Seq<u8>, lo: int, hi: int, want: u32) -> bool {
    digits_from(s, lo) < hi && digits(s, digits_from(s, lo), hi) && num(s, digits_from(s, lo), hi) == want as int
}

// The second word after `Uid:` (from `a` to the line end `e`) reads as `want`.
spec fn second_word_is(s: Seq<u8>, a: int, e: int, want: u32) -> bool {
    w1(s, a, e) < e && w2(s, a, e) < e && number_is(s, w2(s, a, e), w2e(s, a, e), want)
}

// The first `Uid:` line starts at `p` and ends at `e`.
spec fn uid_line(s: Seq<u8>, p: int, e: int) -> bool {
    first_uid(s, p) && eol(s, p + 4, e)
}

// The whole rule.
spec fn effective_uid_is(s: Seq<u8>, want: u32) -> bool {
    exists|p: int, e: int| #[trigger] uid_line(s, p, e) && second_word_is(s, p + 4, e, want)
}

proof fn first_uid_unique(s: Seq<u8>, p: int, q: int)
    requires
        first_uid(s, p),
        first_uid(s, q),
    ensures
        p == q,
{
    if p < q {
        assert(!(line_start(s, p) && uid_at(s, p)));
    } else if q < p {
        assert(!(line_start(s, q) && uid_at(s, q)));
    }
}

proof fn eol_unique(s: Seq<u8>, a: int, e: int, f: int)
    requires
        eol(s, a, e),
        eol(s, a, f),
    ensures
        e == f,
{
    if e < f {
        assert(s[e] != 10u8);
    } else if f < e {
        assert(s[f] != 10u8);
    }
}

proof fn white_width(s: Seq<u8>, i: int, e: int)
    ensures
        0 <= white(s, i, e) <= 3,
        white(s, i, e) > 0 ==> i + white(s, i, e) <= e,
{
}

proof fn skip_bounds(s: Seq<u8>, i: int, e: int)
    requires
        0 <= i <= e <= s.len(),
    ensures
        i <= skip_space(s, i, e) <= e,
        i <= skip_word(s, i, e) <= e,
        skip_word(s, i, e) < e ==> white(s, skip_word(s, i, e), e) > 0,
        skip_space(s, i, e) < e ==> white(s, skip_space(s, i, e), e) == 0,
    decreases e - i,
{
    white_width(s, i, e);
    if i < e {
        if white(s, i, e) > 0 {
            skip_bounds(s, i + white(s, i, e), e);
        } else {
            skip_bounds(s, i + 1, e);
        }
    }
}

proof fn num_nonnegative(s: Seq<u8>, lo: int, hi: int)
    requires
        digits(s, lo, hi),
    ensures
        num(s, lo, hi) >= 0,
    decreases hi - lo,
{
    if hi > lo {
        num_nonnegative(s, lo, hi - 1);
    }
}

fn euid_matches(status: &[u8], want: u32) -> (result: bool)
    ensures
        result == effective_uid_is(status@, want),
        (forall|p: int| !(#[trigger] line_start(status@, p) && uid_at(status@, p))) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Uid:\t1\t7\n
    let a = [85u8, 105, 100, 58, 9, 49, 9, 55, 10];
    let r = euid_matches(&a, 7);
    proof {
        assert(first_uid(a@, 0));
        assert(eol(a@, 4, 8));
        assert(white(a@, 4, 8) == 1);
        assert(skip_space(a@, 5, 8) == 5);
        assert(skip_space(a@, 4, 8) == 5);
        assert(skip_word(a@, 6, 8) == 6);
        assert(skip_word(a@, 5, 8) == 6);
        assert(skip_space(a@, 7, 8) == 7);
        assert(skip_space(a@, 6, 8) == 7);
        assert(skip_word(a@, 8, 8) == 8);
        assert(skip_word(a@, 7, 8) == 8);
        assert(num(a@, 7, 7) == 0);
        assert(num(a@, 7, 8) == 7);
        assert(second_word_is(a@, 4, 8, 7));
        assert(uid_line(a@, 0, 8));
    }
    assert(r);
    let r = euid_matches(&a, 1);
    proof {
        assert(num(a@, 7, 8) == 7);
        assert(!second_word_is(a@, 4, 8, 1));
        assert forall|p: int, e: int| #[trigger] uid_line(a@, p, e) implies !second_word_is(a@, p + 4, e, 1) by {
            first_uid_unique(a@, p, 0);
            eol_unique(a@, 4, e, 8);
        }
    }
    assert(!r);
    let empty: [u8; 0] = [];
    let r = euid_matches(&empty, 0);
    assert(!r);
}

}
