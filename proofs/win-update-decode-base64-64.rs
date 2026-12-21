use vstd::prelude::*;

verus! {

/// The value of one base64 digit of either alphabet, or -1 for any other byte.
spec fn sextet(c: u8) -> int {
    if 65 <= c <= 90 {
        c - 65
    } else if 97 <= c <= 122 {
        c - 71
    } else if 48 <= c <= 57 {
        c + 4
    } else if c == 43 || c == 45 {
        62
    } else if c == 47 || c == 95 {
        63
    } else {
        -1
    }
}

/// Every byte of `s` is a digit.
spec fn all_digits(s: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < s.len() ==> sextet(#[trigger] s[i]) >= 0
}

/// The digit values of `s`, in order.
spec fn values(s: Seq<u8>) -> Seq<int>
    decreases s.len(),
{
    if s.len() == 0 {
        Seq::<int>::empty()
    } else {
        values(s.drop_last()).push(sextet(s.last()))
    }
}

/// The number that digits of `base` spell, most significant first.
spec fn number(x: Seq<int>, base: int) -> int
    decreases x.len(),
{
    if x.len() == 0 { 0 } else { number(x.drop_last(), base) * base + x.last() }
}

spec fn bytes_number(o: Seq<u8>) -> int
    decreases o.len(),
{
    if o.len() == 0 { 0 } else { bytes_number(o.drop_last()) * 256 + o.last() }
}

/// 2 to the power k.
spec fn p2(k: int) -> int
    decreases k,
{
    if k <= 0 { 1 } else { 2 * p2(k - 1) }
}

proof fn lemma_p2_values()
    ensures
        p2(0) == 1, p2(2) == 4, p2(4) == 16, p2(6) == 64,
{
    reveal_with_fuel(p2, 7);
}

proof fn lemma_three(s: Seq<u8>)
    requires
        s.len() == 3,
    ensures
        number(values(s), 64) == sextet(s[0]) * 4096 + sextet(s[1]) * 64 + sextet(s[2]),
{
    reveal_with_fuel(values, 4);
    reveal_with_fuel(number, 4);
    assert(s.drop_last() =~= seq![s[0], s[1]]);
    assert(s.drop_last().drop_last() =~= seq![s[0]]);
    assert(s.drop_last().drop_last().drop_last() =~= Seq::<u8>::empty());
    let x = seq![sextet(s[0]), sextet(s[1]), sextet(s[2])];
    assert(values(s) =~= x);
    assert(x.drop_last() =~= seq![sextet(s[0]), sextet(s[1])]);
    assert(x.drop_last().drop_last() =~= seq![sextet(s[0])]);
    assert(x.drop_last().drop_last().drop_last() =~= Seq::<int>::empty());
}

proof fn lemma_two_bytes(o: Seq<u8>)
    requires
        o.len() == 2,
    ensures
        bytes_number(o) == o[0] * 256 + o[1],
{
    reveal_with_fuel(bytes_number, 3);
    assert(o.drop_last().drop_last() =~= Seq::<u8>::empty());
}

fn base64_digits_bytes(s: &[u8]) -> (result: Option<Vec<u8>>)
    ensures
        result.is_none() <==> (s@.len() == 0 || !all_digits(s@)),
        result matches Some(out) ==> out@.len() == 6 * s@.len() / 8,
        result matches Some(out) ==> bytes_number(out@) == number(values(s@), 64) / p2(((6 * s@.len()) % 8) as int),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "" has no digits.
    let empty: [u8; 0] = [];
    let r = base64_digits_bytes(&empty);
    assert(r.is_none());
    // "Z": one digit, six bits, no whole byte.
    let one: [u8; 1] = [90];
    let r = base64_digits_bytes(&one);
    assert(sextet(one@[0]) >= 0);
    assert(all_digits(one@));
    assert(r matches Some(v) && v@.len() == 0);
    // "Zm8" is "fo".
    let fo: [u8; 3] = [90, 109, 56];
    let r = base64_digits_bytes(&fo);
    proof {
        assert(sextet(fo@[0]) == 25 && sextet(fo@[1]) == 38 && sextet(fo@[2]) == 60);
        assert(all_digits(fo@));
        lemma_three(fo@);
        lemma_p2_values();
        assert(104892int / 4 == 26223);
        if let Some(v) = r {
            lemma_two_bytes(v@);
        }
    }
    assert(r matches Some(v) && v@.len() == 2 && v@[0] == 102 && v@[1] == 111);
    // "-_8": the URL-safe digits, 0xfb 0xff.
    let url: [u8; 3] = [45, 95, 56];
    let r = base64_digits_bytes(&url);
    proof {
        assert(sextet(url@[0]) == 62 && sextet(url@[1]) == 63 && sextet(url@[2]) == 60);
        assert(all_digits(url@));
        lemma_three(url@);
        lemma_p2_values();
        assert(258044int / 4 == 64511);
        if let Some(v) = r {
            lemma_two_bytes(v@);
        }
    }
    assert(r matches Some(v) && v@.len() == 2 && v@[0] == 0xfb && v@[1] == 0xff);
    // "+/8": the standard digits give the same bytes.
    let std: [u8; 3] = [43, 47, 56];
    let r = base64_digits_bytes(&std);
    proof {
        assert(sextet(std@[0]) == 62 && sextet(std@[1]) == 63 && sextet(std@[2]) == 60);
        assert(all_digits(std@));
        lemma_three(std@);
        lemma_p2_values();
        if let Some(v) = r {
            lemma_two_bytes(v@);
        }
    }
    assert(r matches Some(v) && v@.len() == 2 && v@[0] == 0xfb && v@[1] == 0xff);
    // "Zm=": an '=' left inside the text is refused.
    let inner_pad: [u8; 3] = [90, 109, 61];
    let r = base64_digits_bytes(&inner_pad);
    assert(sextet(inner_pad@[2]) < 0);
    assert(r.is_none());
    // "Zm9!": a byte outside both alphabets.
    let bad: [u8; 4] = [90, 109, 57, 33];
    let r = base64_digits_bytes(&bad);
    assert(sextet(bad@[3]) < 0);
    assert(r.is_none());
}

}
