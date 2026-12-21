use vstd::prelude::*;

verus! {

/// The RFC 4648 standard alphabet: the value of each digit.
spec fn digit_value(c: u8) -> Option<u8> {
    if 65 <= c <= 90 {
        Some((c - 65) as u8)
    } else if 97 <= c <= 122 {
        Some((c - 97 + 26) as u8)
    } else if 48 <= c <= 57 {
        Some((c - 48 + 52) as u8)
    } else if c == 43 {
        Some(62u8)
    } else if c == 47 {
        Some(63u8)
    } else {
        None
    }
}

/// The digit for a 6-bit value.
spec fn digit(v: int) -> u8 {
    if v < 26 {
        (65 + v) as u8
    } else if v < 52 {
        (97 + v - 26) as u8
    } else if v < 62 {
        (48 + v - 52) as u8
    } else if v == 62 {
        43u8
    } else {
        47u8
    }
}

/// The canonical padded base64 encoding of v, three bytes to four digits.
spec fn encode(v: Seq<u8>) -> Seq<u8>
    decreases v.len(),
{
    if v.len() == 0 {
        Seq::empty()
    } else {
        let x = v[0] as int;
        if v.len() == 1 {
            seq![digit(x / 4), digit((x % 4) * 16), 61u8, 61u8]
        } else {
            let y = v[1] as int;
            if v.len() == 2 {
                seq![digit(x / 4), digit((x % 4) * 16 + y / 16), digit((y % 16) * 4), 61u8]
            } else {
                let z = v[2] as int;
                seq![digit(x / 4), digit((x % 4) * 16 + y / 16), digit((y % 16) * 4 + z / 64), digit(z % 64)]
                    + encode(v.subrange(3, v.len() as int))
            }
        }
    }
}

spec fn byte1(a: u8, b: u8) -> u8 {
    (a * 4 + b / 16) as u8
}

spec fn byte2(b: u8, c: u8) -> u8 {
    ((b % 16) * 16 + c / 4) as u8
}

spec fn byte3(c: u8, d: u8) -> u8 {
    ((c % 4) * 64 + d) as u8
}

/// Decoding four digits at a time, as the parser reads them: `=` only in the
/// last group, as its fourth digit or as its third and fourth; the unused
/// bits before the padding are ignored.
spec fn dec(s: Seq<u8>) -> Option<Seq<u8>>
    decreases s.len(),
{
    if s.len() == 0 {
        Some(Seq::empty())
    } else if s.len() < 4 {
        None
    } else {
        let last = s.len() == 4;
        let pad2 = s[2] == 61;
        let pad3 = s[3] == 61;
        match (digit_value(s[0]), digit_value(s[1])) {
            (Some(a), Some(b)) => {
                if (pad2 || pad3) && !last {
                    None
                } else if pad2 && !pad3 {
                    None
                } else if pad2 {
                    Some(seq![byte1(a, b)])
                } else if pad3 {
                    match digit_value(s[2]) {
                        Some(c) => Some(seq![byte1(a, b), byte2(b, c)]),
                        None => None,
                    }
                } else {
                    match (digit_value(s[2]), digit_value(s[3])) {
                        (Some(c), Some(d)) => match dec(s.subrange(4, s.len() as int)) {
                            Some(r) => Some(seq![byte1(a, b), byte2(b, c), byte3(c, d)] + r),
                            None => None,
                        },
                        _ => None,
                    }
                }
            },
            _ => None,
        }
    }
}

spec fn prepend(p: Seq<u8>, o: Option<Seq<u8>>) -> Option<Seq<u8>> {
    match o {
        Some(r) => Some(p + r),
        None => None,
    }
}

proof fn lemma_digit(v: int)
    requires 0 <= v < 64,
    ensures
        digit_value(digit(v)) == Some(v as u8),
        digit(v) != 61,
{
}

proof fn lemma_digit_value(c: u8)
    requires digit_value(c) is Some,
    ensures
        digit_value(c).unwrap() < 64,
        digit(digit_value(c).unwrap() as int) == c,
        c != 61,
{
}

proof fn lemma_bits(a: u8, b: u8, c: u8, d: u8, n: u32)
    requires
        a < 64,
        b < 64,
        c < 64,
        d < 64,
        n == ((a as u32) << 18u32) | ((b as u32) << 12u32) | ((c as u32) << 6u32) | (d as u32),
    ensures
        (n >> 16u32) as u8 == byte1(a, b),
        (n >> 8u32) as u8 == byte2(b, c),
        n as u8 == byte3(c, d),
{
    assert((n >> 16u32) as u8 == (a * 4 + b / 16) as u8) by (bit_vector)
        requires a < 64, b < 64, c < 64, d < 64,
            n == ((a as u32) << 18u32) | ((b as u32) << 12u32) | ((c as u32) << 6u32) | (d as u32);
    assert((n >> 8u32) as u8 == ((b % 16) * 16 + c / 4) as u8) by (bit_vector)
        requires a < 64, b < 64, c < 64, d < 64,
            n == ((a as u32) << 18u32) | ((b as u32) << 12u32) | ((c as u32) << 6u32) | (d as u32);
    assert(n as u8 == ((c % 4) * 64 + d) as u8) by (bit_vector)
        requires a < 64, b < 64, c < 64, d < 64,
            n == ((a as u32) << 18u32) | ((b as u32) << 12u32) | ((c as u32) << 6u32) | (d as u32);
}

proof fn lemma_encode_len(v: Seq<u8>)
    ensures
        encode(v).len() % 4 == 0,
        v.len() > 0 ==> encode(v).len() > 0,
    decreases v.len(),
{
    if v.len() >= 3 {
        lemma_encode_len(v.subrange(3, v.len() as int));
    }
}

/// Every canonical encoding of a nonempty string decodes to that string.
proof fn lemma_dec_complete(v: Seq<u8>)
    requires v.len() > 0,
    ensures dec(encode(v)) == Some(v),
    decreases v.len(),
{
    let s = encode(v);
    let x = v[0] as int;
    let a = (x / 4) as u8;
    lemma_digit(x / 4);
    if v.len() == 1 {
        let b = ((x % 4) * 16) as u8;
        lemma_digit((x % 4) * 16);
        assert(byte1(a, b) == v[0]);
        assert(s == seq![digit(x / 4), digit((x % 4) * 16), 61u8, 61u8]);
        assert(digit_value(s[0]) == Some(a));
        assert(digit_value(s[1]) == Some(b));
        assert(seq![v[0]] =~= v);
        assert(dec(s) == Some(seq![byte1(a, b)]));
    } else if v.len() == 2 {
        let y = v[1] as int;
        let b = ((x % 4) * 16 + y / 16) as u8;
        let c = ((y % 16) * 4) as u8;
        lemma_digit((x % 4) * 16 + y / 16);
        lemma_digit((y % 16) * 4);
        assert(b / 16 == x % 4 && b % 16 == y / 16);
        assert(byte1(a, b) == v[0]);
        assert(byte2(b, c) == v[1]);
        assert(s == seq![digit(x / 4), digit((x % 4) * 16 + y / 16), digit((y % 16) * 4), 61u8]);
        assert(digit_value(s[0]) == Some(a));
        assert(digit_value(s[1]) == Some(b));
        assert(digit_value(s[2]) == Some(c));
        assert(seq![v[0], v[1]] =~= v);
        assert(dec(s) == Some(seq![byte1(a, b), byte2(b, c)]));
    } else {
        let y = v[1] as int;
        let z = v[2] as int;
        let b = ((x % 4) * 16 + y / 16) as u8;
        let c = ((y % 16) * 4 + z / 64) as u8;
        let d = (z % 64) as u8;
        lemma_digit((x % 4) * 16 + y / 16);
        lemma_digit((y % 16) * 4 + z / 64);
        lemma_digit(z % 64);
        assert(b / 16 == x % 4 && b % 16 == y / 16);
        assert(c / 4 == y % 16 && c % 4 == z / 64);
        assert(byte1(a, b) == v[0]);
        assert(byte2(b, c) == v[1]);
        assert(byte3(c, d) == v[2]);
        let tail = v.subrange(3, v.len() as int);
        assert(s.subrange(4, s.len() as int) =~= encode(tail));
        if tail.len() > 0 {
            lemma_dec_complete(tail);
        } else {
            assert(encode(tail) =~= Seq::<u8>::empty());
        }
        assert(seq![v[0], v[1], v[2]] + tail =~= v);
        assert(digit_value(s[0]) == Some(a));
        assert(digit_value(s[1]) == Some(b));
        assert(digit_value(s[2]) == Some(c));
        assert(digit_value(s[3]) == Some(d));
        assert(dec(s.subrange(4, s.len() as int)) == Some(tail));
        assert(dec(s) == Some(seq![byte1(a, b), byte2(b, c), byte3(c, d)] + tail));
    }
}

proof fn lemma_dec_len(s: Seq<u8>)
    requires s.len() % 4 != 0,
    ensures dec(s) is None,
    decreases s.len(),
{
    if s.len() >= 4 {
        lemma_dec_len(s.subrange(4, s.len() as int));
    }
}

fn base64_value(b: u8) -> (result: Option<u8>)
    ensures
        result == digit_value(b),
        result matches Some(v) ==> v < 64,
{
/* EXECUTABLE_BODY:value */
}

fn decode_base64(s: &[u8], value: impl Fn(u8) -> Option<u8>) -> (result: Option<Vec<u8>>)
    requires
        forall|x: u8| value.requires((x,)),
        forall|x: u8, r: Option<u8>| value.ensures((x,), r) ==> r == digit_value(x),
    ensures
        match result {
            Some(v) => dec(s@) == Some(v@),
            None => dec(s@) is None,
        },
        forall|w: Seq<u8>| w.len() > 0 && #[trigger] encode(w) == s@ ==> (result matches Some(v) && v@ == w),
{
/* EXECUTABLE_BODY:decode */
}

fn main() {
    let r = base64_value(65);
    assert(r == Some(0u8));
    let r = base64_value(47);
    assert(r == Some(63u8));
    let r = base64_value(61);
    assert(r == None::<u8>);
    // "Zg==" is "f".
    let f: [u8; 4] = [90, 103, 61, 61];
    let r = decode_base64(&f, base64_value);
    assert(dec(f@) == Some(seq![102u8]));
    match r {
        Some(v) => assert(v@ =~= seq![102u8]),
        None => assert(false),
    }
    // "Zh==": unused bits set, still "f".
    let lax: [u8; 4] = [90, 104, 61, 61];
    let r = decode_base64(&lax, base64_value);
    assert(dec(lax@) == Some(seq![102u8]));
    assert(r is Some);
    // "Zm9v" is "foo".
    let foo: [u8; 4] = [90, 109, 57, 118];
    let r = decode_base64(&foo, base64_value);
    proof {
        assert(foo@.subrange(4, 4) =~= Seq::<u8>::empty());
        assert(dec(foo@.subrange(4, 4)) == Some(Seq::<u8>::empty()));
        assert(digit_value(foo@[0]) == Some(25u8) && digit_value(foo@[1]) == Some(38u8));
        assert(digit_value(foo@[2]) == Some(61u8) && digit_value(foo@[3]) == Some(47u8));
        assert(byte1(25, 38) == 102 && byte2(38, 61) == 111 && byte3(61, 47) == 111);
        assert(seq![102u8, 111, 111] + Seq::<u8>::empty() =~= seq![102u8, 111, 111]);
    }
    assert(dec(foo@) == Some(seq![102u8, 111, 111]));
    match r {
        Some(v) => assert(v@ =~= seq![102u8, 111, 111]),
        None => assert(false),
    }
    // Empty input is empty.
    let empty: [u8; 0] = [];
    let r = decode_base64(&empty, base64_value);
    match r {
        Some(v) => assert(v@.len() == 0),
        None => assert(false),
    }
    // Not a multiple of four, a pad at the third digit alone, a pad before
    // the last group.
    let abc: [u8; 3] = [97, 98, 99];
    let r = decode_base64(&abc, base64_value);
    assert(r is None);
    let third: [u8; 4] = [97, 98, 61, 99];
    let r = decode_base64(&third, base64_value);
    assert(r is None);
    let early: [u8; 8] = [90, 103, 61, 61, 90, 103, 61, 61];
    let r = decode_base64(&early, base64_value);
    assert(r is None);
}

}
