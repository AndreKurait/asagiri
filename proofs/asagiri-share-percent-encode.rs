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

/// One more input byte adds its encoding at the end (the form the witnesses use).
proof fn lemma_enc_prefix(s: Seq<u8>, k: int)
    requires 0 <= k < s.len(),
    ensures enc(s.subrange(0, k + 1)) == enc(s.subrange(0, k)) + enc_byte(s[k]),
{
    assert(s.subrange(0, k + 1) =~= s.subrange(0, k).push(s[k]));
    lemma_enc_append(s.subrange(0, k), s[k]);
}

/// The encoding of two pieces is the two encodings, one after the other.
proof fn lemma_enc_concat(a: Seq<u8>, b: Seq<u8>)
    ensures enc(a + b) == enc(a) + enc(b),
    decreases b.len(),
{
    if b.len() == 0 {
        assert(a + b =~= a);
        assert(enc(b) =~= Seq::<u8>::empty());
        assert(enc(a) + enc(b) =~= enc(a));
    } else {
        let c = b.drop_last();
        lemma_enc_concat(a, c);
        assert(a + b =~= (a + c).push(b.last()));
        assert(b =~= c.push(b.last()));
        lemma_enc_append(a + c, b.last());
        lemma_enc_append(c, b.last());
        assert(enc(a + b) =~= enc(a) + enc(b));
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

// The witnesses' encodings, one input byte at a time (instead of unfolding enc 15 deep in
// main, which ran out of the solver's resource limit at 30% of the default budget on x86-64 Linux).
proof fn witness_email_front(s: Seq<u8>)
    requires s == seq![97u8, 100u8, 97u8, 43u8, 120u8, 64u8, 97u8],
    ensures enc(s) == seq![97u8, 100u8, 97u8, 37u8, 50u8, 66u8, 120u8, 37u8, 52u8, 48u8, 97u8],
{
    assert(s.subrange(0, 0) =~= Seq::<u8>::empty());
    lemma_enc_prefix(s, 0);
    assert(enc(s.subrange(0, 1)) =~= seq![97u8]);
    lemma_enc_prefix(s, 1);
    assert(enc(s.subrange(0, 2)) =~= seq![97u8, 100u8]);
    lemma_enc_prefix(s, 2);
    assert(enc(s.subrange(0, 3)) =~= seq![97u8, 100u8, 97u8]);
    lemma_enc_prefix(s, 3);
    assert(enc(s.subrange(0, 4)) =~= seq![97u8, 100u8, 97u8, 37u8, 50u8, 66u8]);
    lemma_enc_prefix(s, 4);
    assert(enc(s.subrange(0, 5)) =~= seq![97u8, 100u8, 97u8, 37u8, 50u8, 66u8, 120u8]);
    lemma_enc_prefix(s, 5);
    assert(enc(s.subrange(0, 6)) =~= seq![97u8, 100u8, 97u8, 37u8, 50u8, 66u8, 120u8, 37u8, 52u8, 48u8]);
    lemma_enc_prefix(s, 6);
    assert(enc(s.subrange(0, 7)) =~= seq![97u8, 100u8, 97u8, 37u8, 50u8, 66u8, 120u8, 37u8, 52u8, 48u8, 97u8]);
    assert(s.subrange(0, 7) =~= s);
}

proof fn witness_email_back(s: Seq<u8>)
    requires s == seq![99u8, 109u8, 101u8, 46u8, 100u8, 101u8, 118u8],
    ensures enc(s) == seq![99u8, 109u8, 101u8, 46u8, 100u8, 101u8, 118u8],
{
    assert(s.subrange(0, 0) =~= Seq::<u8>::empty());
    lemma_enc_prefix(s, 0);
    assert(enc(s.subrange(0, 1)) =~= seq![99u8]);
    lemma_enc_prefix(s, 1);
    assert(enc(s.subrange(0, 2)) =~= seq![99u8, 109u8]);
    lemma_enc_prefix(s, 2);
    assert(enc(s.subrange(0, 3)) =~= seq![99u8, 109u8, 101u8]);
    lemma_enc_prefix(s, 3);
    assert(enc(s.subrange(0, 4)) =~= seq![99u8, 109u8, 101u8, 46u8]);
    lemma_enc_prefix(s, 4);
    assert(enc(s.subrange(0, 5)) =~= seq![99u8, 109u8, 101u8, 46u8, 100u8]);
    lemma_enc_prefix(s, 5);
    assert(enc(s.subrange(0, 6)) =~= seq![99u8, 109u8, 101u8, 46u8, 100u8, 101u8]);
    lemma_enc_prefix(s, 6);
    assert(enc(s.subrange(0, 7)) =~= seq![99u8, 109u8, 101u8, 46u8, 100u8, 101u8, 118u8]);
    assert(s.subrange(0, 7) =~= s);
}

proof fn witness_email(s: Seq<u8>)
    requires s == seq![97u8, 100u8, 97u8, 43u8, 120u8, 64u8, 97u8, 99u8, 109u8, 101u8, 46u8, 100u8, 101u8, 118u8],
    ensures enc(s) == seq![97u8, 100u8, 97u8, 37u8, 50u8, 66u8, 120u8, 37u8, 52u8, 48u8, 97u8, 99u8, 109u8, 101u8, 46u8, 100u8, 101u8, 118u8],
{
    let (a, b) = (s.subrange(0, 7), s.subrange(7, 14));
    assert(a =~= seq![97u8, 100u8, 97u8, 43u8, 120u8, 64u8, 97u8]);
    assert(b =~= seq![99u8, 109u8, 101u8, 46u8, 100u8, 101u8, 118u8]);
    witness_email_front(a);
    witness_email_back(b);
    assert(s =~= a + b);
    lemma_enc_concat(a, b);
    assert(enc(a) + enc(b) =~= seq![97u8, 100u8, 97u8, 37u8, 50u8, 66u8, 120u8, 37u8, 52u8, 48u8, 97u8, 99u8, 109u8, 101u8, 46u8, 100u8, 101u8, 118u8]);
}

proof fn witness_edges(s: Seq<u8>)
    requires s == seq![45u8, 95u8, 46u8, 126u8, 37u8, 0u8, 255u8],
    ensures enc(s) == seq![45u8, 95u8, 46u8, 126u8, 37u8, 50u8, 53u8, 37u8, 48u8, 48u8, 37u8, 70u8, 70u8],
{
    assert(s.subrange(0, 0) =~= Seq::<u8>::empty());
    lemma_enc_prefix(s, 0);
    assert(enc(s.subrange(0, 1)) =~= seq![45u8]);
    lemma_enc_prefix(s, 1);
    assert(enc(s.subrange(0, 2)) =~= seq![45u8, 95u8]);
    lemma_enc_prefix(s, 2);
    assert(enc(s.subrange(0, 3)) =~= seq![45u8, 95u8, 46u8]);
    lemma_enc_prefix(s, 3);
    assert(enc(s.subrange(0, 4)) =~= seq![45u8, 95u8, 46u8, 126u8]);
    lemma_enc_prefix(s, 4);
    assert(enc(s.subrange(0, 5)) =~= seq![45u8, 95u8, 46u8, 126u8, 37u8, 50u8, 53u8]);
    lemma_enc_prefix(s, 5);
    assert(enc(s.subrange(0, 6)) =~= seq![45u8, 95u8, 46u8, 126u8, 37u8, 50u8, 53u8, 37u8, 48u8, 48u8]);
    lemma_enc_prefix(s, 6);
    assert(enc(s.subrange(0, 7)) =~= seq![45u8, 95u8, 46u8, 126u8, 37u8, 50u8, 53u8, 37u8, 48u8, 48u8, 37u8, 70u8, 70u8]);
    assert(s.subrange(0, 7) =~= s);
}

// The witnesses get a prover of their own: checked after a rejected body in the same solver,
// they ran out of its resource limit at 30% of the default budget on x86-64 Linux.
#[verifier::spinoff_prover]
fn main() {
    // ada+x@acme.dev -> ada%2Bx%40acme.dev
    let email: [u8; 14] = [97, 100, 97, 43, 120, 64, 97, 99, 109, 101, 46, 100, 101, 118];
    let r = percent_encode(&email);
    proof {
        witness_email(email@);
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
        witness_edges(edges@);
    }
    assert(r@ =~= seq![45u8, 95, 46, 126, 37, 50, 53, 37, 48, 48, 37, 70, 70]);
}

}
