use vstd::prelude::*;

verus! {

/// `x` is the ASCII letter `lower` in either case.
spec fn letter(x: u8, lower: u8) -> bool {
    x == lower || x + 32 == lower
}

/// `bearer`, in any ASCII case, at `i`.
spec fn word_at(b: Seq<u8>, i: int) -> bool {
    &&& 0 <= i && i + 6 <= b.len()
    &&& letter(b[i], 98)
    &&& letter(b[i + 1], 101)
    &&& letter(b[i + 2], 97)
    &&& letter(b[i + 3], 114)
    &&& letter(b[i + 4], 101)
    &&& letter(b[i + 5], 114)
}

spec fn blank(c: u8) -> bool {
    c == 32 || c == 9
}

/// An ASCII letter, digit or one of `-._~+/=`.
spec fn token_byte(c: u8) -> bool {
    (97 <= c <= 122) || (65 <= c <= 90) || (48 <= c <= 57) || c == 45 || c == 46 || c == 95 || c == 126 || c == 43 || c == 47 || c == 61
}

/// An ASCII letter, digit or `_`.
spec fn word_byte(c: u8) -> bool {
    (97 <= c <= 122) || (65 <= c <= 90) || (48 <= c <= 57) || c == 95
}

/// How many spaces and tabs start at `j`.
spec fn blanks(b: Seq<u8>, j: int) -> nat
    decreases b.len() - j,
{
    if 0 <= j < b.len() && blank(b[j]) { 1 + blanks(b, j + 1) } else { 0 }
}

/// How many token bytes start at `j`.
spec fn run(b: Seq<u8>, j: int) -> nat
    decreases b.len() - j,
{
    if 0 <= j < b.len() && token_byte(b[j]) { 1 + run(b, j + 1) } else { 0 }
}

/// The token ranges from `i` on: at the first `bearer` at or after `i`,
/// skip the blanks after it and then the token run; take that run when the
/// word does not follow a word byte, at least one blank was skipped and the
/// run is at least 8 long; go on after the run.
spec fn spans(b: Seq<u8>, i: int) -> Seq<(usize, usize)>
    decreases b.len() - i via spans_decreases
{
    if i < 0 || i >= b.len() {
        Seq::empty()
    } else if word_at(b, i) {
        let start = i + 6 + blanks(b, i + 6);
        let end = start + run(b, start);
        if (i == 0 || !word_byte(b[i - 1])) && start > i + 6 && end - start >= 8 {
            seq![(start as usize, end as usize)] + spans(b, end)
        } else {
            spans(b, end)
        }
    } else {
        spans(b, i + 1)
    }
}

#[via_fn]
proof fn spans_decreases(b: Seq<u8>, i: int) {
    if 0 <= i < b.len() && word_at(b, i) {
        lemma_blanks(b, i + 6);
        lemma_run(b, i + 6 + blanks(b, i + 6));
    }
}

proof fn lemma_blanks(b: Seq<u8>, j: int)
    requires
        0 <= j <= b.len(),
    ensures
        j + blanks(b, j) <= b.len(),
        forall|k: int| j <= k < j + blanks(b, j) ==> blank(#[trigger] b[k]),
        j + blanks(b, j) < b.len() ==> !blank(b[j + blanks(b, j)]),
    decreases b.len() - j,
{
    if j < b.len() && blank(b[j]) {
        lemma_blanks(b, j + 1);
    }
}

proof fn lemma_run(b: Seq<u8>, j: int)
    requires
        0 <= j <= b.len(),
    ensures
        j + run(b, j) <= b.len(),
        forall|k: int| j <= k < j + run(b, j) ==> token_byte(#[trigger] b[k]),
        j + run(b, j) < b.len() ==> !token_byte(b[j + run(b, j)]),
    decreases b.len() - j,
{
    if j < b.len() && token_byte(b[j]) {
        lemma_run(b, j + 1);
    }
}

/// Range `k` of `s` lies inside the block after `i`, holds at least 8
/// token bytes right after a space or tab, and is the whole token run (the
/// next byte, if any, is not a token byte).
spec fn placed(b: Seq<u8>, s: Seq<(usize, usize)>, k: int, i: int) -> bool {
    &&& i < s[k].0 && s[k].0 + 8 <= s[k].1 && s[k].1 <= b.len()
    &&& blank(b[s[k].0 - 1])
    &&& (s[k].1 < b.len() ==> !token_byte(b[s[k].1 as int]))
    &&& forall|m: int| s[k].0 <= m < s[k].1 ==> token_byte(#[trigger] b[m])
}

/// Every range is placed, and the ranges are in order with a gap between
/// neighbours.
spec fn good(b: Seq<u8>, s: Seq<(usize, usize)>, i: int) -> bool {
    &&& forall|k: int| 0 <= k < s.len() ==> #[trigger] placed(b, s, k, i)
    &&& forall|k: int| 0 < k < s.len() ==> #[trigger] s[k].0 > s[k - 1].1
}

proof fn lemma_good(b: Seq<u8>, i: int)
    requires
        0 <= i,
        b.len() <= usize::MAX,
    ensures
        good(b, spans(b, i), i),
    decreases b.len() - i,
{
    if i < b.len() {
        if word_at(b, i) {
            lemma_blanks(b, i + 6);
            let start = i + 6 + blanks(b, i + 6);
            lemma_run(b, start);
            let end = start + run(b, start);
            lemma_good(b, end);
            let rest = spans(b, end);
            if (i == 0 || !word_byte(b[i - 1])) && start > i + 6 && end - start >= 8 {
                let s = seq![(start as usize, end as usize)] + rest;
                assert(spans(b, i) == s);
                assert forall|k: int| 0 <= k < s.len() implies #[trigger] placed(b, s, k, i) by {
                    if k == 0 {
                        assert(s[0] == (start as usize, end as usize));
                        assert(s[0].0 as int == start && s[0].1 as int == end);
                        assert(blank(b[start - 1]));
                    } else {
                        assert(s[k] == rest[k - 1]);
                        assert(placed(b, rest, k - 1, end));
                    }
                }
                assert forall|k: int| 0 < k < s.len() implies #[trigger] s[k].0 > s[k - 1].1 by {
                    assert(s[k] == rest[k - 1]);
                    assert(placed(b, rest, k - 1, end));
                    if k > 1 {
                        assert(s[k - 1] == rest[k - 2]);
                        assert(rest[k - 1].0 > rest[k - 2].1);
                    }
                }
            } else {
                assert(spans(b, i) == rest);
                assert forall|k: int| 0 <= k < rest.len() implies #[trigger] placed(b, rest, k, i) by {
                    assert(placed(b, rest, k, end));
                }
            }
        } else {
            lemma_good(b, i + 1);
            let rest = spans(b, i + 1);
            assert(spans(b, i) == rest);
            assert forall|k: int| 0 <= k < rest.len() implies #[trigger] placed(b, rest, k, i) by {
                assert(placed(b, rest, k, i + 1));
            }
        }
    }
}

/// Setting bit 5 lowers exactly the upper-case form of each letter of `bearer`.
proof fn lemma_fold(x: u8)
    ensures
        ((x | 0x20) == 98u8) == letter(x, 98),
        ((x | 0x20) == 101u8) == letter(x, 101),
        ((x | 0x20) == 97u8) == letter(x, 97),
        ((x | 0x20) == 114u8) == letter(x, 114),
{
    assert(((x | 0x20) == 98u8) == (x == 98u8 || x == 66u8)) by (bit_vector);
    assert(((x | 0x20) == 101u8) == (x == 101u8 || x == 69u8)) by (bit_vector);
    assert(((x | 0x20) == 97u8) == (x == 97u8 || x == 65u8)) by (bit_vector);
    assert(((x | 0x20) == 114u8) == (x == 114u8 || x == 82u8)) by (bit_vector);
}

fn bearer_spans(b: &[u8]) -> (result: Vec<(usize, usize)>)
    ensures
        result@ == spans(b@, 0),
        good(b@, result@, 0),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "Bearer abcdefgh": the 8-byte token after the word and a space.
    let one: [u8; 15] = [66, 101, 97, 114, 101, 114, 32, 97, 98, 99, 100, 101, 102, 103, 104];
    let r = bearer_spans(&one);
    proof {
        reveal_with_fuel(blanks, 3);
        reveal_with_fuel(run, 10);
        assert(word_at(one@, 0));
        assert(blanks(one@, 6) == 1);
        assert(run(one@, 7) == 8);
        assert(spans(one@, 15) == Seq::<(usize, usize)>::empty());
        assert(spans(one@, 0) == seq![(7usize, 15usize)] + spans(one@, 15));
    }
    assert(r@ == seq![(7usize, 15usize)]);
    // "Bearer abcdefg": a 7-byte token stays.
    let short: [u8; 14] = [66, 101, 97, 114, 101, 114, 32, 97, 98, 99, 100, 101, 102, 103];
    let r = bearer_spans(&short);
    proof {
        reveal_with_fuel(blanks, 3);
        reveal_with_fuel(run, 10);
        assert(word_at(short@, 0));
        assert(blanks(short@, 6) == 1);
        assert(run(short@, 7) == 7);
        assert(spans(short@, 14) == Seq::<(usize, usize)>::empty());
        assert(spans(short@, 0) == spans(short@, 14));
    }
    assert(r@ == Seq::<(usize, usize)>::empty());
}

/// "bearerabcdefgh": no blank after the word.
fn witness_no_blank() {
    let b: [u8; 14] = [98, 101, 97, 114, 101, 114, 97, 98, 99, 100, 101, 102, 103, 104];
    let r = bearer_spans(&b);
    proof {
        reveal_with_fuel(blanks, 3);
        reveal_with_fuel(run, 10);
        assert(word_at(b@, 0));
        assert(blanks(b@, 6) == 0);
        assert(run(b@, 6) == 8);
        assert(spans(b@, 14) == Seq::<(usize, usize)>::empty());
        assert(spans(b@, 0) == spans(b@, 14));
    }
    assert(r@ == Seq::<(usize, usize)>::empty());
}

/// "_bearer\tabcdefgh": the word follows a word byte.
fn witness_inside_word() {
    let b: [u8; 16] = [95, 98, 101, 97, 114, 101, 114, 9, 97, 98, 99, 100, 101, 102, 103, 104];
    let r = bearer_spans(&b);
    proof {
        reveal_with_fuel(blanks, 3);
        reveal_with_fuel(run, 10);
        assert(!word_at(b@, 0));
        assert(spans(b@, 0) == spans(b@, 1));
        assert(word_at(b@, 1));
        assert(blanks(b@, 7) == 1);
        assert(run(b@, 8) == 8);
        assert(spans(b@, 16) == Seq::<(usize, usize)>::empty());
        assert(spans(b@, 1) == spans(b@, 16));
    }
    assert(r@ == Seq::<(usize, usize)>::empty());
}

/// "x BEARER\t abcdefgh]": upper case, a tab and a space, then a token
/// that ends at a byte outside the token alphabet.
fn witness_upper_tab() {
    let b: [u8; 19] = [120, 32, 66, 69, 65, 82, 69, 82, 9, 32, 97, 98, 99, 100, 101, 102, 103, 104, 93];
    let r = bearer_spans(&b);
    proof {
        reveal_with_fuel(blanks, 4);
        reveal_with_fuel(run, 10);
        assert(!word_at(b@, 0));
        assert(spans(b@, 0) == spans(b@, 1));
        assert(!word_at(b@, 1));
        assert(spans(b@, 1) == spans(b@, 2));
        assert(word_at(b@, 2));
        assert(blanks(b@, 8) == 2);
        assert(run(b@, 10) == 8);
        assert(!word_at(b@, 18));
        assert(spans(b@, 18) == spans(b@, 19));
        assert(spans(b@, 19) == Seq::<(usize, usize)>::empty());
        assert(spans(b@, 2) == seq![(10usize, 18usize)] + spans(b@, 18));
    }
    assert(r@ == seq![(10usize, 18usize)]);
}

}
