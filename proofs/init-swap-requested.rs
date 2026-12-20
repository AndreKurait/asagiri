use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

/// ASCII whitespace as `u8::is_ascii_whitespace` (so `split_ascii_whitespace`)
/// has it: space, tab, line feed, form feed, carriage return.
spec fn ws(c: u8) -> bool {
    c == 32 || c == 9 || c == 10 || c == 12 || c == 13
}

/// `s[i..j]` is one of the words `split_ascii_whitespace` yields: nonempty,
/// no whitespace in it, whitespace or an end of `s` on either side.
spec fn word(s: Seq<u8>, i: int, j: int) -> bool {
    &&& 0 <= i < j <= s.len()
    &&& (i == 0 || ws(s[i - 1]))
    &&& (j == s.len() || ws(s[j]))
    &&& forall|k: int| i <= k < j ==> !ws(#[trigger] s[k])
}

/// `asagiri.swap=`
spec fn key() -> Seq<u8> {
    seq![97u8, 115, 97, 103, 105, 114, 105, 46, 115, 119, 97, 112, 61]
}

/// `s[i..j]` is a word that starts with the key.
spec fn key_word(s: Seq<u8>, i: int, j: int) -> bool {
    word(s, i, j) && j - i >= 13 && s.subrange(i, i + 13) == key()
}

/// `s[i..j]` is the last word that starts with the key.
spec fn last_key_word(s: Seq<u8>, i: int, j: int) -> bool {
    key_word(s, i, j) && forall|i2: int, j2: int| #[trigger] key_word(s, i2, j2) ==> i2 <= i
}

spec fn is_digit(c: u8) -> bool {
    48 <= c <= 57
}

/// The value of decimal digits.
spec fn digits_value(d: Seq<u8>) -> int
    decreases d.len(),
{
    if d.len() == 0 {
        0
    } else {
        digits_value(d.drop_last()) * 10 + (d.last() - 48)
    }
}

/// The digits of a number text: without one leading '+'.
spec fn digits_of(t: Seq<u8>) -> Seq<u8> {
    if t.len() > 0 && t[0] == 43 { t.drop_first() } else { t }
}

/// `str::parse::<u64>`: an optional '+', then one or more decimal digits
/// whose value fits in 64 bits; anything else is an error (None).
spec fn decimal(t: Seq<u8>) -> Option<u64> {
    let d = digits_of(t);
    if d.len() > 0 && (forall|k: int| 0 <= k < d.len() ==> is_digit(#[trigger] d[k])) && digits_value(d) <= u64::MAX {
        Some(digits_value(d) as u64)
    } else {
        None
    }
}

proof fn lemma_word_end(s: Seq<u8>, i: int, j1: int, j2: int)
    requires
        word(s, i, j1),
        word(s, i, j2),
    ensures
        j1 == j2,
{
    if j1 < j2 {
        assert(!ws(s[j1]));
    } else if j2 < j1 {
        assert(!ws(s[j2]));
    }
}

proof fn lemma_digits_nonneg(d: Seq<u8>)
    requires
        forall|k: int| 0 <= k < d.len() ==> is_digit(#[trigger] d[k]),
    ensures
        digits_value(d) >= 0,
    decreases d.len(),
{
    if d.len() > 0 {
        let p = d.drop_last();
        assert forall|k: int| 0 <= k < p.len() implies is_digit(#[trigger] p[k]) by {
            assert(p[k] == d[k]);
        }
        lemma_digits_nonneg(p);
    }
}

/// More digits never make a smaller value.
proof fn lemma_prefix_le(d: Seq<u8>, n: int)
    requires
        0 <= n <= d.len(),
        forall|k: int| 0 <= k < d.len() ==> is_digit(#[trigger] d[k]),
    ensures
        digits_value(d.subrange(0, n)) <= digits_value(d),
    decreases d.len(),
{
    if n < d.len() {
        let p = d.drop_last();
        assert forall|k: int| 0 <= k < p.len() implies is_digit(#[trigger] p[k]) by {
            assert(p[k] == d[k]);
        }
        lemma_prefix_le(p, n);
        assert(p.subrange(0, n) =~= d.subrange(0, n));
        lemma_digits_nonneg(p);
    } else {
        assert(d.subrange(0, n) =~= d);
    }
}

/// The digits of the value `s[from..to]`.
spec fn dg(s: Seq<u8>, from: int, to: int) -> Seq<u8> {
    digits_of(s.subrange(from, to))
}

/// Where those digits start in `s`.
spec fn ds(s: Seq<u8>, from: int, to: int) -> int {
    to - dg(s, from, to).len()
}

fn requested(cmdline: &str) -> (result: Option<u64>)
    ensures
        (forall|i: int, j: int| !#[trigger] key_word(utf8(cmdline), i, j)) ==> result == None::<u64>,
        forall|i: int, j: int| #[trigger] last_key_word(utf8(cmdline), i, j) ==> result == decimal(utf8(cmdline).subrange(i + 13, j)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none = requested("quiet");
    proof {
        reveal_strlit("quiet");
        vstd::utf8::is_ascii_chars_encode_utf8("quiet"@);
        assert(utf8("quiet").len() == 5);
    }
    assert(none.is_none());
    // One word with the key: its value.
    let one = requested("asagiri.swap=7");
    proof {
        reveal_strlit("asagiri.swap=7");
        vstd::utf8::is_ascii_chars_encode_utf8("asagiri.swap=7"@);
        let s = utf8("asagiri.swap=7");
        assert(s =~= seq![97u8, 115, 97, 103, 105, 114, 105, 46, 115, 119, 97, 112, 61, 55]);
        assert(s.subrange(0, 13) =~= key());
        assert(key_word(s, 0, 14));
        assert forall|i2: int, j2: int| #[trigger] key_word(s, i2, j2) implies i2 <= 0 by {
            if i2 > 0 {
                assert(!ws(s[i2 - 1]));
            }
        }
        assert(last_key_word(s, 0, 14));
        let t = s.subrange(13, 14);
        assert(t =~= seq![55u8]);
        assert(digits_of(t) =~= seq![55u8]);
        assert(seq![55u8].drop_last() =~= Seq::<u8>::empty());
        assert(seq![55u8].last() == 55);
        assert(digits_value(Seq::<u8>::empty()) == 0);
        assert(digits_value(seq![55u8]) == 7);
        assert(decimal(t) == Some(7u64));
    }
    assert(one == Some(7u64));
    // The last word with the key counts, even when it is no number.
    let two = requested("asagiri.swap=7 asagiri.swap=+");
    proof {
        reveal_strlit("asagiri.swap=7 asagiri.swap=+");
        vstd::utf8::is_ascii_chars_encode_utf8("asagiri.swap=7 asagiri.swap=+"@);
        let s = utf8("asagiri.swap=7 asagiri.swap=+");
        assert(s =~= seq![97u8, 115, 97, 103, 105, 114, 105, 46, 115, 119, 97, 112, 61, 55, 32,
            97, 115, 97, 103, 105, 114, 105, 46, 115, 119, 97, 112, 61, 43]);
        assert(s.subrange(15, 28) =~= key());
        assert(key_word(s, 15, 29));
        assert forall|i2: int, j2: int| #[trigger] key_word(s, i2, j2) implies i2 <= 15 by {
            if i2 > 15 {
                assert(!ws(s[i2 - 1]));
            }
        }
        assert(last_key_word(s, 15, 29));
        let t = s.subrange(28, 29);
        assert(t =~= seq![43u8]);
        assert(digits_of(t).len() == 0);
    }
    assert(two.is_none());
    // A longer key is not the key.
    let other = requested("asagiri.swapfile=1");
    proof {
        reveal_strlit("asagiri.swapfile=1");
        vstd::utf8::is_ascii_chars_encode_utf8("asagiri.swapfile=1"@);
        let s = utf8("asagiri.swapfile=1");
        assert(s =~= seq![97u8, 115, 97, 103, 105, 114, 105, 46, 115, 119, 97, 112, 102, 105, 108, 101, 61, 49]);
        assert forall|i2: int, j2: int| !#[trigger] key_word(s, i2, j2) by {
            if key_word(s, i2, j2) {
                if i2 > 0 {
                    assert(!ws(s[i2 - 1]));
                } else {
                    assert(s.subrange(0, 13)[12] != key()[12]);
                }
            }
        }
    }
    assert(other.is_none());
}

}
