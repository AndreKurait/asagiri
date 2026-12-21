use vstd::prelude::*;

verus! {

/// 256^k for the length widths DER allows here (0 to 4 bytes).
spec fn pow256(k: int) -> int {
    if k <= 0 { 1 } else if k == 1 { 256 } else if k == 2 { 65536 } else if k == 3 { 16777216 } else { 4294967296 }
}

/// The big-endian value of the first `k` bytes of `s`.
spec fn be(s: Seq<u8>, k: int) -> int
    decreases k,
{
    if k <= 0 || k > s.len() { 0 } else { be(s, k - 1) * 256 + s[k - 1] as int }
}

/// One DER element at the start of `b`: its tag, where its content starts
/// and where the element ends. Short-form lengths are one byte below 0x80;
/// long form is 0x80 + n followed by n = 1 to 4 big-endian length bytes.
spec fn elem_def(b: Seq<u8>) -> Option<(u8, int, int)> {
    if b.len() < 2 {
        None
    } else if b[1] < 128 {
        if 2 + b[1] as int <= b.len() { Some((b[0], 2int, 2 + b[1] as int)) } else { None }
    } else {
        let n = b[1] as int - 128;
        if n == 0 || n > 4 || b.len() - 2 < n {
            None
        } else {
            let len = be(b.subrange(2, b.len() as int), n);
            if 2 + n + len <= b.len() { Some((b[0], 2 + n, 2 + n + len)) } else { None }
        }
    }
}

/// The same, kept closed where only its bounds matter (the certificate
/// reader), so the solver does not unfold it at every element read.
#[verifier::opaque]
spec fn elem(b: Seq<u8>) -> Option<(u8, int, int)> {
    elem_def(b)
}

proof fn lemma_elem(b: Seq<u8>)
    ensures
        elem(b) == elem_def(b),
{
    reveal(elem);
}

/// What follows the element at the start of `s`.
spec fn after(s: Seq<u8>) -> Option<Seq<u8>> {
    match elem(s) {
        Some(e) => Some(s.subrange(e.2, s.len() as int)),
        None => None,
    }
}

/// The element at the start of `s` and what follows it, when its tag is 0x30
/// (SEQUENCE, which a Name and a SubjectPublicKeyInfo are).
spec fn sequence(s: Seq<u8>) -> Option<(Seq<u8>, Seq<u8>)> {
    match elem(s) {
        Some(e) => if e.0 == 0x30u8 { Some((s.subrange(0, e.2), s.subrange(e.2, s.len() as int))) } else { None },
        None => None,
    }
}

/// The fields of tbsCertificate from the serial number on: skip the serial
/// and the signature algorithm, then issuer, validity, subject, spki.
spec fn fields(r0: Seq<u8>) -> Option<(Seq<u8>, Seq<u8>, Seq<u8>)> {
    match after(r0) {
        None => None,
        Some(r1) => match after(r1) {
            None => None,
            Some(r2) => match sequence(r2) {
                None => None,
                Some(issuer) => match after(issuer.1) {
                    None => None,
                    Some(r4) => match sequence(r4) {
                        None => None,
                        Some(subject) => match sequence(subject.1) {
                            None => None,
                            Some(spki) => Some((issuer.0, subject.0, spki.0)),
                        },
                    },
                },
            },
        },
    }
}

/// The issuer, subject and public key of the certificate `d`: one SEQUENCE
/// filling `d` whose content starts with the SEQUENCE tbsCertificate, read
/// after its optional [0] version element.
spec fn ident(d: Seq<u8>) -> Option<(Seq<u8>, Seq<u8>, Seq<u8>)> {
    match elem(d) {
        None => None,
        Some(c) => if c.0 != 0x30u8 || c.2 != d.len() {
            None
        } else {
            let cert = d.subrange(c.1, c.2);
            match elem(cert) {
                None => None,
                Some(t) => if t.0 != 0x30u8 {
                    None
                } else {
                    let tbs = cert.subrange(t.1, t.2);
                    let r0 = match elem(tbs) {
                        Some(v) => if v.0 == 0xa0u8 { tbs.subrange(v.2, tbs.len() as int) } else { tbs },
                        None => tbs,
                    };
                    fields(r0)
                },
            }
        },
    }
}

/// `s` is exactly one DER element, tagged SEQUENCE.
spec fn whole_sequence(s: Seq<u8>) -> bool {
    match elem(s) {
        Some(e) => e.0 == 0x30u8 && e.2 == s.len(),
        None => false,
    }
}

/// What the element reader returns for `b`.
spec fn read(b: Seq<u8>, r: Option<(u8, &[u8], &[u8])>) -> bool {
    match elem(b) {
        None => r is None,
        Some(e) => r matches Some(v) && v.0 == e.0 && v.1@ == b.subrange(e.1, e.2) && v.2@ == b.subrange(e.2, b.len() as int),
    }
}

proof fn lemma_be_bound(s: Seq<u8>, k: int)
    requires
        0 <= k <= 4,
        k <= s.len(),
    ensures
        0 <= be(s, k) < pow256(k),
    decreases k,
{
    if k > 0 {
        lemma_be_bound(s, k - 1);
        let p = be(s, k - 1);
        let q = pow256(k - 1);
        assert(p * 256 + (s[k - 1] as int) < q * 256) by (nonlinear_arith)
            requires 0 <= p < q, 0 <= s[k - 1] as int <= 255;
        assert(pow256(k) == q * 256);
    }
}

/// The value of the first `k` bytes depends on those bytes only.
proof fn lemma_be_prefix(s: Seq<u8>, t: Seq<u8>, k: int)
    requires
        0 <= k <= s.len(),
        k <= t.len(),
        forall|i: int| 0 <= i < k ==> s[i] == t[i],
    ensures
        be(s, k) == be(t, k),
    decreases k,
{
    if k > 0 {
        lemma_be_prefix(s, t, k - 1);
    }
}

/// Where an element's content starts and ends, and that its tag is the first byte.
proof fn lemma_elem_bounds(s: Seq<u8>)
    ensures
        elem(s) matches Some(e) ==> (2 <= e.1 <= e.2 <= s.len() && e.1 <= 6 && e.0 == s[0]),
{
    reveal(elem);
    if s.len() >= 2 && s[1] >= 128 {
        let n = s[1] as int - 128;
        if n > 0 && n <= 4 && s.len() - 2 >= n {
            lemma_be_bound(s.subrange(2, s.len() as int), n);
        }
    }
}

/// An element read from a longer input is read the same from exactly its
/// own bytes: it is a complete DER element.
proof fn lemma_elem_prefix(s: Seq<u8>)
    requires
        elem(s) is Some,
    ensures
        elem(s.subrange(0, elem(s).unwrap().2)) == Some((elem(s).unwrap().0, elem(s).unwrap().1, elem(s).unwrap().2)),
{
    reveal(elem);
    lemma_elem_bounds(s);
    let e = elem(s).unwrap();
    let p = s.subrange(0, e.2);
    assert(p.len() == e.2);
    assert(p[0] == s[0] && p[1] == s[1]);
    if s[1] >= 128 {
        let n = s[1] as int - 128;
        assert(p.len() - 2 >= n);
        lemma_be_prefix(s.subrange(2, s.len() as int), p.subrange(2, p.len() as int), n);
    }
}

fn der_element(b: &[u8]) -> (result: Option<(u8, &[u8], &[u8])>)
    ensures
        read(b@, result),
        result matches Some(r) ==> r.0 == b@[0],
        result matches Some(r) ==> r.1@.len() + r.2@.len() + 2 <= b@.len() <= r.1@.len() + r.2@.len() + 6,
{
/* EXECUTABLE_BODY:element */
}

// Its own solver context: the certificate reader needs none of the length lemmas.
#[verifier::spinoff_prover]
fn identity_of(der: &[u8], element: impl Fn(&[u8]) -> Option<(u8, &[u8], &[u8])>) -> (result: Option<(&[u8], &[u8], &[u8])>)
    requires
        forall|b: &[u8]| #[trigger] element.requires((b,)),
        forall|b: &[u8], r: Option<(u8, &[u8], &[u8])>| #[trigger] element.ensures((b,), r) ==> read(b@, r),
    ensures
        result is None <==> ident(der@) is None,
        result matches Some(r) ==> ident(der@) == Some((r.0@, r.1@, r.2@)),
        result matches Some(r) ==> whole_sequence(der@),
        result matches Some(r) ==> whole_sequence(r.0@),
        result matches Some(r) ==> whole_sequence(r.1@),
        result matches Some(r) ==> whole_sequence(r.2@),
{
/* EXECUTABLE_BODY:identity */
}

#[verifier::spinoff_prover]
fn main() {
    // Short form, and the boundary just before long form.
    let short: [u8; 4] = [0x04, 0x01, 0xaa, 0xbb];
    let r = der_element(&short);
    proof { lemma_elem(short@); }
    assert(elem(short@) == Some((4u8, 2int, 3int)));
    match r {
        Some(v) => {
            assert(v.0 == 4u8 && v.1@ =~= seq![0xaau8] && v.2@ =~= seq![0xbbu8]);
        },
        None => assert(false),
    }
    let empty: [u8; 0] = [];
    let r_empty = der_element(&empty);
    proof { lemma_elem(empty@); }
    assert(r_empty is None);
    let one: [u8; 1] = [0x30];
    let r_one = der_element(&one);
    proof { lemma_elem(one@); }
    assert(r_one is None);
    let cut: [u8; 3] = [0x30, 0x02, 0x00];
    let r_cut = der_element(&cut);
    proof { lemma_elem(cut@); }
    assert(r_cut is None);
    let full: [u8; 2] = [0x30, 0x00];
    proof { lemma_elem(full@); }
    assert(elem(full@) == Some((0x30u8, 2int, 2int)));
    let r_full = der_element(&full);
    proof { lemma_elem(full@); }
    assert(r_full is Some);
    // Long form with one and with two length bytes.
    let long1: [u8; 4] = [0x30, 0x81, 0x01, 0x07];
    assert(be(long1@.subrange(2, 4), 1) == 1) by {
        assert(be(long1@.subrange(2, 4), 0) == 0);
        assert(long1@.subrange(2, 4)[0] == 1u8);
    }
    proof { lemma_elem(long1@); }
    assert(elem(long1@) == Some((0x30u8, 3int, 4int)));
    match der_element(&long1) {
        Some(v) => assert(v.1@ =~= seq![0x07u8] && v.2@.len() == 0),
        None => assert(false),
    }
    let long2: [u8; 5] = [0x30, 0x82, 0x00, 0x01, 0x09];
    assert(be(long2@.subrange(2, 5), 2) == 1) by {
        assert(be(long2@.subrange(2, 5), 0) == 0);
        assert(be(long2@.subrange(2, 5), 1) == 0);
        assert(long2@.subrange(2, 5)[0] == 0u8 && long2@.subrange(2, 5)[1] == 1u8);
    }
    proof { lemma_elem(long2@); }
    assert(elem(long2@) == Some((0x30u8, 4int, 5int)));
    let r_long2 = der_element(&long2);
    proof { lemma_elem(long2@); }
    assert(r_long2 is Some);
    // 0x80 (indefinite) and five length bytes are refused, and so is a length past the end.
    let indefinite: [u8; 3] = [0x30, 0x80, 0x00];
    let r_indefinite = der_element(&indefinite);
    proof { lemma_elem(indefinite@); }
    assert(r_indefinite is None);
    let five: [u8; 8] = [0x30, 0x85, 0, 0, 0, 0, 0, 0];
    let r_five = der_element(&five);
    proof { lemma_elem(five@); }
    assert(r_five is None);
    let past: [u8; 4] = [0x30, 0x81, 0x02, 0x00];
    assert(be(past@.subrange(2, 4), 1) == 2) by {
        assert(be(past@.subrange(2, 4), 0) == 0);
        assert(past@.subrange(2, 4)[0] == 2u8);
    }
    let r_past = der_element(&past);
    proof { lemma_elem(past@); }
    assert(r_past is None);
    // Four length bytes give a large length, which the input cannot fill.
    let four: [u8; 7] = [0x30, 0x84, 0xff, 0xff, 0xff, 0xff, 0x00];
    let r_four = der_element(&four);
    proof { lemma_elem(four@); }
    proof {
        let s = four@.subrange(2, 7);
        assert(s[0] == 255u8 && s[1] == 255u8 && s[2] == 255u8 && s[3] == 255u8);
        assert(be(s, 0) == 0);
        assert(be(s, 1) == 255);
        assert(be(s, 2) == 65535);
        assert(be(s, 3) == 16777215);
        assert(be(s, 4) == 4294967295);
    }
    assert(r_four is None);

    // A certificate with issuer R, subject R and key "key" (no version).
    let c: [u8; 22] = [
        0x30, 20, 0x30, 18,
        0x02, 1, 1,
        0x30, 0,
        0x30, 1, 0x52,
        0x30, 0,
        0x30, 1, 0x52,
        0x30, 3, 0x6b, 0x65, 0x79,
    ];
    let r = identity_of(&c, der_element);
    proof {
        reveal(elem);
        let d = c@;
        assert(elem(d) == Some((0x30u8, 2int, 22int)));
        let cert = d.subrange(2, 22);
        assert(cert[0] == 0x30u8 && cert[1] == 18u8 && cert.len() == 20);
        assert(elem(cert) == Some((0x30u8, 2int, 20int)));
        let tbs = cert.subrange(2, 20);
        assert(tbs =~= d.subrange(4, 22));
        assert(tbs[0] == 2u8 && tbs[1] == 1u8);
        assert(elem(tbs) == Some((2u8, 2int, 3int)));
        let r1 = tbs.subrange(3, 18);
        assert(after(tbs) == Some(r1));
        assert(r1 =~= d.subrange(7, 22));
        assert(elem(r1) == Some((0x30u8, 2int, 2int)));
        let r2 = r1.subrange(2, 15);
        assert(r2 =~= d.subrange(9, 22));
        assert(after(r1) == Some(r2));
        assert(elem(r2) == Some((0x30u8, 2int, 3int)));
        let r3 = r2.subrange(3, 13);
        assert(r3 =~= d.subrange(12, 22));
        assert(sequence(r2) == Some((r2.subrange(0, 3), r3)));
        assert(elem(r3) == Some((0x30u8, 2int, 2int)));
        let r4 = r3.subrange(2, 10);
        assert(r4 =~= d.subrange(14, 22));
        assert(after(r3) == Some(r4));
        assert(elem(r4) == Some((0x30u8, 2int, 3int)));
        let r5 = r4.subrange(3, 8);
        assert(r5 =~= d.subrange(17, 22));
        assert(sequence(r4) == Some((r4.subrange(0, 3), r5)));
        assert(elem(r5) == Some((0x30u8, 2int, 5int)));
        assert(sequence(r5) == Some((r5.subrange(0, 5), r5.subrange(5, 5))));
        assert(ident(d) == Some((r2.subrange(0, 3), r4.subrange(0, 3), r5.subrange(0, 5))));
    }
    match r {
        Some(v) => {
            assert(v.0@ =~= seq![0x30u8, 1, 0x52]);
            assert(v.1@ =~= seq![0x30u8, 1, 0x52]);
            assert(v.2@ =~= seq![0x30u8, 3, 0x6b, 0x65, 0x79]);
        },
        None => assert(false),
    }
    // One byte past the certificate: refused.
    let tail: [u8; 3] = [0x30, 0, 0];
    let r = identity_of(&tail, der_element);
    proof { lemma_elem(tail@); }
    assert(elem(tail@) == Some((0x30u8, 2int, 2int)));
    assert(r is None);
    // Not a SEQUENCE: refused.
    let octets: [u8; 2] = [0x04, 0];
    let r = identity_of(&octets, der_element);
    proof { lemma_elem(octets@); }
    assert(elem(octets@) == Some((0x04u8, 2int, 2int)));
    assert(r is None);
}

}
