// The runner inserts the production bodies of crates/asagiri/src/share/base64_value.rs
// unchanged and of crates/asagiri/src/share/decode_base64_strict.rs, adding only the
// loop invariant and proof steps from asagiri-share-decode-base64-strict-*.txt.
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

/// Whether s is the canonical padded encoding of some nonempty byte string.
#[verifier::opaque]
spec fn canonical(s: Seq<u8>) -> bool {
    exists|v: Seq<u8>| v.len() > 0 && #[trigger] encode(v) == s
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

/// Decoding four digits at a time, as the parser reads them. Opaque: the
/// parser's loop reads it one group at a time through lemma_dec_first.
#[verifier::opaque]
spec fn dec(s: Seq<u8>) -> Option<Seq<u8>>
    decreases s.len(),
{
    if s.len() == 0 {
        Some(Seq::empty())
    } else if s.len() < 4 {
        None
    } else {
        let last = s.len() == 4;
        match (digit_value(s[0]), digit_value(s[1])) {
            (Some(a), Some(b)) => {
                if s[2] == 61 {
                    if last && s[3] == 61 && b % 16 == 0 { Some(seq![byte1(a, b)]) } else { None }
                } else if s[3] == 61 {
                    match digit_value(s[2]) {
                        Some(c) => if last && c % 4 == 0 { Some(seq![byte1(a, b), byte2(b, c)]) } else { None },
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

/// The first group of four digits of s, the way the parser reads it: the
/// decoded group prepended to the rest, or no decoding at all.
proof fn lemma_dec_first(s: Seq<u8>)
    requires
        s.len() >= 4,
    ensures ({
        let rest = s.subrange(4, s.len() as int);
        let (a, b, c, d) = (digit_value(s[0]), digit_value(s[1]), digit_value(s[2]), digit_value(s[3]));
        &&& (a is None || b is None) ==> dec(s) is None
        &&& (a is Some && b is Some && s[2] == 61) ==> if s.len() == 4 && s[3] == 61 && b.unwrap() % 16 == 0 {
            dec(s) == prepend(seq![byte1(a.unwrap(), b.unwrap())], dec(rest))
        } else {
            dec(s) is None
        }
        &&& (a is Some && b is Some && s[2] != 61 && s[3] == 61) ==> if s.len() == 4 && c is Some && c.unwrap() % 4 == 0 {
            dec(s) == prepend(seq![byte1(a.unwrap(), b.unwrap()), byte2(b.unwrap(), c.unwrap())], dec(rest))
        } else {
            dec(s) is None
        }
        &&& (a is Some && b is Some && s[2] != 61 && s[3] != 61) ==> if c is Some && d is Some {
            dec(s) == prepend(seq![byte1(a.unwrap(), b.unwrap()), byte2(b.unwrap(), c.unwrap()), byte3(c.unwrap(), d.unwrap())], dec(rest))
        } else {
            dec(s) is None
        }
    }),
{
    reveal_with_fuel(dec, 2);
    let rest = s.subrange(4, s.len() as int);
    if s.len() == 4 {
        assert(rest =~= Seq::<u8>::empty());
        assert forall|g: Seq<u8>| g + Seq::<u8>::empty() =~= g by {}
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

proof fn lemma_bits(a: u8, b: u8, c: u8, d: u8)
    requires a < 64, b < 64, c < 64, d < 64,
    ensures
        (a << 2) | (b >> 4) == byte1(a, b),
        (b << 4) | (c >> 2) == byte2(b, c),
        (c << 6) | d == byte3(c, d),
        b & 0x0f == b % 16,
        c & 0x03 == c % 4,
{
    assert((a << 2) | (b >> 4) == (a * 4 + b / 16) as u8) by (bit_vector)
        requires a < 64, b < 64;
    assert((b << 4) | (c >> 2) == ((b % 16) * 16 + c / 4) as u8) by (bit_vector)
        requires b < 64, c < 64;
    assert((c << 6) | d == ((c % 4) * 64 + d) as u8) by (bit_vector)
        requires c < 64, d < 64;
    assert(b & 0x0f == b % 16) by (bit_vector);
    assert(c & 0x03 == c % 4) by (bit_vector);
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

/// A decoded string re-encodes to its input.
proof fn lemma_dec_sound(s: Seq<u8>, v: Seq<u8>)
    requires s.len() > 0, dec(s) == Some(v),
    ensures v.len() > 0, encode(v) == s,
    decreases s.len(),
{
    reveal(dec);
    let a = digit_value(s[0]).unwrap();
    let b = digit_value(s[1]).unwrap();
    lemma_digit_value(s[0]);
    lemma_digit_value(s[1]);
    let x = byte1(a, b) as int;
    assert(x == a * 4 + b / 16);
    assert(x / 4 == a && x % 4 == b / 16);
    if s[2] == 61 {
        assert(v =~= seq![byte1(a, b)]);
        assert((x % 4) * 16 == b);
        assert(encode(v) =~= s);
    } else if s[3] == 61 {
        let c = digit_value(s[2]).unwrap();
        lemma_digit_value(s[2]);
        let y = byte2(b, c) as int;
        assert(y == (b % 16) * 16 + c / 4);
        assert(y / 16 == b % 16 && y % 16 == c / 4);
        assert(v =~= seq![byte1(a, b), byte2(b, c)]);
        assert((x % 4) * 16 + y / 16 == b);
        assert((y % 16) * 4 == c);
        assert(encode(v) =~= s);
    } else {
        let c = digit_value(s[2]).unwrap();
        let d = digit_value(s[3]).unwrap();
        lemma_digit_value(s[2]);
        lemma_digit_value(s[3]);
        let y = byte2(b, c) as int;
        let z = byte3(c, d) as int;
        assert(y == (b % 16) * 16 + c / 4);
        assert(z == (c % 4) * 64 + d);
        assert(y / 16 == b % 16 && y % 16 == c / 4);
        assert(z / 64 == c % 4 && z % 64 == d);
        let rest = s.subrange(4, s.len() as int);
        let r = dec(rest).unwrap();
        assert(v =~= seq![byte1(a, b), byte2(b, c), byte3(c, d)] + r);
        assert(v.subrange(3, v.len() as int) =~= r);
        if rest.len() > 0 {
            lemma_dec_sound(rest, r);
        } else {
            assert(r =~= Seq::<u8>::empty());
        }
        assert((x % 4) * 16 + y / 16 == b);
        assert((y % 16) * 4 + z / 64 == c);
        assert(v.len() >= 3);
        assert(v[0] as int == x && v[1] as int == y && v[2] as int == z);
        assert(encode(r) == rest);
        assert(encode(v) == seq![digit(x / 4), digit((x % 4) * 16 + y / 16), digit((y % 16) * 4 + z / 64), digit(z % 64)] + encode(r));
        assert(digit(x / 4) == s[0] && digit((x % 4) * 16 + y / 16) == s[1]);
        assert(digit((y % 16) * 4 + z / 64) == s[2] && digit(z % 64) == s[3]);
        assert(s =~= seq![s[0], s[1], s[2], s[3]] + rest);
        assert(encode(v) =~= s);
    }
}

/// Every canonical encoding of a nonempty string decodes to that string.
proof fn lemma_dec_complete(v: Seq<u8>)
    requires v.len() > 0,
    ensures dec(encode(v)) == Some(v),
    decreases v.len(),
{
    reveal(dec);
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
        assert(b % 16 == 0);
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
        assert(c % 4 == 0);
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
    reveal(dec);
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

fn decode_base64_strict(bytes: &[u8], value: impl Fn(u8) -> Option<u8>) -> (result: Option<Vec<u8>>)
    requires
        forall|x: u8| value.requires((x,)),
        forall|x: u8, r: Option<u8>| value.ensures((x,), r) ==> r == digit_value(x),
    ensures
        result matches Some(v) ==> v@.len() > 0 && encode(v@) == bytes@,
        result is None ==> !canonical(bytes@),
        result matches Some(v) ==> forall|w: Seq<u8>| w.len() > 0 && #[trigger] encode(w) == bytes@ ==> w == v@,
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
    proof {
        reveal(dec);
    }
    // "YWI=" is "ab".
    let ab: [u8; 4] = [89, 87, 73, 61];
    let r = decode_base64_strict(&ab, base64_value);
    proof {
        reveal(canonical);
        assert(encode(seq![97u8, 98]) =~= ab@);
        assert(canonical(ab@));
    }
    assert(r is Some);
    // "YWL=": the unused low bits are not zero.
    let bad: [u8; 4] = [89, 87, 76, 61];
    let r = decode_base64_strict(&bad, base64_value);
    proof {
        assert(dec(bad@) is None);
        assert forall|v: Seq<u8>| v.len() > 0 implies #[trigger] encode(v) != bad@ by {
            if encode(v) == bad@ {
                lemma_dec_complete(v);
            }
        }
    }
    assert(r is None);
    // The empty input and an unpadded tail.
    let empty: [u8; 0] = [];
    let r = decode_base64_strict(&empty, base64_value);
    proof {
        assert forall|v: Seq<u8>| v.len() > 0 implies #[trigger] encode(v) != empty@ by {
            lemma_encode_len(v);
        }
    }
    assert(r is None);
    // A digit outside the alphabet.
    let symbol: [u8; 4] = [89, 87, 73, 33];
    let r = decode_base64_strict(&symbol, base64_value);
    proof {
        reveal(canonical);
        assert(dec(symbol@) is None);
        assert forall|v: Seq<u8>| v.len() > 0 implies #[trigger] encode(v) != symbol@ by {
            if encode(v) == symbol@ {
                lemma_dec_complete(v);
            }
        }
        assert(!canonical(symbol@));
    }
    assert(r is None);
}

}
