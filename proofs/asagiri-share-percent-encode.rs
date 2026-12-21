// The runner inserts the production body of crates/asagiri/src/share/percent_encode.rs,
// adding only the loop invariant and proof step from asagiri-share-percent-encode-*.txt.
use vstd::prelude::*;

verus! {

/// RFC 3986 unreserved: A-Z a-z 0-9 - _ . ~
spec fn unreserved(b: u8) -> bool {
    (65 <= b <= 90) || (97 <= b <= 122) || (48 <= b <= 57) || b == 45 || b == 95 || b == 46 || b == 126
}

/// The uppercase hex digit of n < 16.
spec fn hex(n: int) -> u8 {
    if n < 10 { (48 + n) as u8 } else { (55 + n) as u8 }
}

/// The value of an uppercase hex digit.
spec fn hex_value(c: u8) -> int {
    if c <= 57 { c - 48 } else { c - 55 }
}

/// One input byte, encoded.
spec fn enc_byte(b: u8) -> Seq<u8> {
    if unreserved(b) { seq![b] } else { seq![37u8, hex(b as int / 16), hex(b as int % 16)] }
}

/// The encoding of a whole input, byte by byte from the front.
spec fn enc(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() == 0 { Seq::empty() } else { enc_byte(s[0]) + enc(s.subrange(1, s.len() as int)) }
}

/// Percent-decoding: %XY is the byte 16 * X + Y, any other byte stands for itself.
spec fn dec(t: Seq<u8>) -> Seq<u8>
    decreases t.len(),
{
    if t.len() == 0 {
        Seq::empty()
    } else if t[0] == 37 && t.len() >= 3 {
        seq![(16 * hex_value(t[1]) + hex_value(t[2])) as u8] + dec(t.subrange(3, t.len() as int))
    } else {
        seq![t[0]] + dec(t.subrange(1, t.len() as int))
    }
}

/// How many bytes of s are escaped.
spec fn escaped(s: Seq<u8>) -> int
    decreases s.len(),
{
    if s.len() == 0 { 0 } else { (if unreserved(s[0]) { 0int } else { 1int }) + escaped(s.subrange(1, s.len() as int)) }
}

proof fn lemma_enc_append(s: Seq<u8>, b: u8)
    ensures enc(s.push(b)) == enc(s) + enc_byte(b),
    decreases s.len(),
{
    if s.len() == 0 {
        assert(s.push(b).subrange(1, 1) =~= Seq::<u8>::empty());
        assert(enc(Seq::<u8>::empty()) =~= Seq::<u8>::empty());
        assert(enc(s.push(b)) =~= enc_byte(b) + enc(Seq::<u8>::empty()));
        assert(enc(s) + enc_byte(b) =~= enc_byte(b));
    } else {
        let rest = s.subrange(1, s.len() as int);
        lemma_enc_append(rest, b);
        assert(s.push(b).subrange(1, s.push(b).len() as int) =~= rest.push(b));
        assert(enc(s.push(b)) =~= enc_byte(s[0]) + enc(rest.push(b)));
        assert(enc(s.push(b)) =~= enc(s) + enc_byte(b));
    }
}

proof fn lemma_hex(n: int)
    requires 0 <= n < 16,
    ensures
        unreserved(hex(n)),
        hex_value(hex(n)) == n,
{
}

/// Every encoded byte is unreserved or '%', and the length grows by two per escape.
proof fn lemma_enc_shape(s: Seq<u8>)
    ensures
        forall|k: int| 0 <= k < enc(s).len() ==> unreserved(#[trigger] enc(s)[k]) || enc(s)[k] == 37,
        enc(s).len() == s.len() + 2 * escaped(s),
    decreases s.len(),
{
    if s.len() > 0 {
        let rest = s.subrange(1, s.len() as int);
        lemma_enc_shape(rest);
        lemma_hex(s[0] as int / 16);
        lemma_hex(s[0] as int % 16);
        let e = enc_byte(s[0]);
        assert forall|k: int| 0 <= k < enc(s).len() implies unreserved(#[trigger] enc(s)[k]) || enc(s)[k] == 37 by {
            if k >= e.len() {
                assert(enc(s)[k] == enc(rest)[k - e.len()]);
            }
        }
    }
}

/// Decoding the encoding gives the input back, so the encoding is injective.
proof fn lemma_round_trip(s: Seq<u8>)
    ensures dec(enc(s)) == s,
    decreases s.len(),
{
    if s.len() > 0 {
        let rest = s.subrange(1, s.len() as int);
        lemma_round_trip(rest);
        let b = s[0];
        let t = enc(s);
        assert(t == enc_byte(b) + enc(rest));
        if unreserved(b) {
            assert(t.subrange(1, t.len() as int) =~= enc(rest));
            assert(b != 37);
        } else {
            lemma_hex(b as int / 16);
            lemma_hex(b as int % 16);
            assert(t.subrange(3, t.len() as int) =~= enc(rest));
            assert(t[1] == hex(b as int / 16) && t[2] == hex(b as int % 16));
            assert((16 * (b as int / 16) + b as int % 16) as u8 == b);
        }
        assert(dec(t) =~= s);
    }
}

fn percent_encode(s: &[u8]) -> (result: Vec<u8>)
    ensures
        result@ == enc(s@),
        forall|k: int| 0 <= k < result@.len() ==> unreserved(#[trigger] result@[k]) || result@[k] == 37,
        forall|k: int| 0 <= k < result@.len() ==> #[trigger] result@[k] < 128,
        result@.len() == s@.len() + 2 * escaped(s@),
        dec(result@) == s@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // ada+x@acme.dev -> ada%2Bx%40acme.dev
    let email: [u8; 14] = [97, 100, 97, 43, 120, 64, 97, 99, 109, 101, 46, 100, 101, 118];
    let r = percent_encode(&email);
    proof {
        reveal_with_fuel(enc, 15);
    }
    assert(r@ =~= seq![97u8, 100, 97, 37, 50, 66, 120, 37, 52, 48, 97, 99, 109, 101, 46, 100, 101, 118]);
    // The empty value.
    let empty: [u8; 0] = [];
    let r = percent_encode(&empty);
    assert(r@.len() == 0);
    // Every unreserved punctuation byte stays; '%' itself, 0x00 and 0xFF are escaped.
    let edges: [u8; 7] = [45, 95, 46, 126, 37, 0, 255];
    let r = percent_encode(&edges);
    proof {
        reveal_with_fuel(enc, 8);
    }
    assert(r@ =~= seq![45u8, 95, 46, 126, 37, 50, 53, 37, 48, 48, 37, 70, 70]);
}

}
