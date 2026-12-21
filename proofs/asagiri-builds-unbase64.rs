use vstd::prelude::*;

verus! {

/// The value of one base64 digit, or -1 for a byte that is skipped.
spec fn sextet(c: u8) -> int {
    if 65 <= c <= 90 {
        c - 65
    } else if 97 <= c <= 122 {
        c - 71
    } else if 48 <= c <= 57 {
        c + 4
    } else if c == 43 {
        62
    } else if c == 47 {
        63
    } else {
        -1
    }
}

/// The digit values of `s`, in order, skipping every other byte.
spec fn sextets(s: Seq<u8>) -> Seq<int>
    decreases s.len(),
{
    if s.len() == 0 {
        Seq::<int>::empty()
    } else if sextet(s.last()) >= 0 {
        sextets(s.drop_last()).push(sextet(s.last()))
    } else {
        sextets(s.drop_last())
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

proof fn lemma_a()
    ensures
        sextets(seq![89u8, 81, 61, 61]).len() == 2,
        number(sextets(seq![89u8, 81, 61, 61]), 64) == 1552,
{
    let b = seq![89u8, 81, 61, 61];
    reveal_with_fuel(sextets, 5);
    reveal_with_fuel(number, 3);
    assert(b.drop_last() =~= seq![89u8, 81, 61]);
    assert(b.drop_last().drop_last() =~= seq![89u8, 81]);
    assert(b.drop_last().drop_last().drop_last() =~= seq![89u8]);
    assert(b.drop_last().drop_last().drop_last().drop_last() =~= Seq::<u8>::empty());
    let x = seq![24int, 16];
    assert(sextets(b) =~= x);
    assert(x.drop_last() =~= seq![24int]);
    assert(seq![24int].drop_last() =~= Seq::<int>::empty());
}

proof fn lemma_ab()
    ensures
        sextets(seq![89u8, 87, 73, 61]).len() == 3,
        number(sextets(seq![89u8, 87, 73, 61]), 64) == 99720,
{
    let b = seq![89u8, 87, 73, 61];
    reveal_with_fuel(sextets, 5);
    reveal_with_fuel(number, 4);
    assert(b.drop_last() =~= seq![89u8, 87, 73]);
    assert(b.drop_last().drop_last() =~= seq![89u8, 87]);
    assert(b.drop_last().drop_last().drop_last() =~= seq![89u8]);
    assert(b.drop_last().drop_last().drop_last().drop_last() =~= Seq::<u8>::empty());
    let x = seq![24int, 22, 8];
    assert(sextets(b) =~= x);
    assert(x.drop_last() =~= seq![24int, 22]);
    assert(seq![24int, 22].drop_last() =~= seq![24int]);
    assert(seq![24int].drop_last() =~= Seq::<int>::empty());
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

/// The digits of "YnVpbGRpbmcK".
spec fn building_digits() -> Seq<int> {
    seq![24int, 39, 21, 41, 27, 6, 17, 41, 27, 38, 28, 10]
}

/// "YnVpbGRpbmcK" in bytes.
spec fn building_text() -> Seq<u8> {
    seq![89u8, 110, 86, 112, 98, 71, 82, 112, 98, 109, 99, 75]
}

proof fn lemma_building_prefix(k: int)
    requires
        0 <= k <= 12,
    ensures
        sextets(building_text().subrange(0, k)) == building_digits().subrange(0, k),
    decreases k,
{
    if k == 0 {
        assert(building_text().subrange(0, 0) =~= Seq::<u8>::empty());
        assert(building_digits().subrange(0, 0) =~= Seq::<int>::empty());
    } else {
        lemma_building_prefix(k - 1);
        assert(building_text().subrange(0, k).drop_last() =~= building_text().subrange(0, k - 1));
        assert(building_digits().subrange(0, k - 1).push(building_digits()[k - 1]) =~= building_digits().subrange(0, k));
    }
}

/// The value of the first k digits of "YnVpbGRpbmcK".
spec fn building_value(k: int) -> int
    decreases k,
{
    if k <= 0 { 0 } else { building_value(k - 1) * 64 + building_digits()[k - 1] }
}

proof fn lemma_building_number(k: int)
    requires
        0 <= k <= 12,
    ensures
        number(building_digits().subrange(0, k), 64) == building_value(k),
    decreases k,
{
    if k > 0 {
        lemma_building_number(k - 1);
        assert(building_digits().subrange(0, k).drop_last() =~= building_digits().subrange(0, k - 1));
    }
}

proof fn lemma_building()
    ensures
        sextets(building_text()).len() == 12,
        number(sextets(building_text()), 64) == 1816241331777049618186,
{
    lemma_building_prefix(12);
    lemma_building_number(12);
    assert(building_text().subrange(0, 12) =~= building_text());
    assert(building_digits().subrange(0, 12) =~= building_digits());
    assert(building_value(12) == 1816241331777049618186) by (compute);
}

proof fn lemma_nine_bytes(o: Seq<u8>)
    requires
        o.len() == 9,
    ensures
        bytes_number(o) == o[0] * 0x10000000000000000 + o[1] * 0x100000000000000 + o[2] * 0x1000000000000
            + o[3] * 0x10000000000 + o[4] * 0x100000000 + o[5] * 0x1000000 + o[6] * 0x10000 + o[7] * 0x100 + o[8],
{
    reveal_with_fuel(bytes_number, 10);
    assert(o.drop_last() =~= o.subrange(0, 8));
    assert(o.subrange(0, 8).drop_last() =~= o.subrange(0, 7));
    assert(o.subrange(0, 7).drop_last() =~= o.subrange(0, 6));
    assert(o.subrange(0, 6).drop_last() =~= o.subrange(0, 5));
    assert(o.subrange(0, 5).drop_last() =~= o.subrange(0, 4));
    assert(o.subrange(0, 4).drop_last() =~= o.subrange(0, 3));
    assert(o.subrange(0, 3).drop_last() =~= o.subrange(0, 2));
    assert(o.subrange(0, 2).drop_last() =~= o.subrange(0, 1));
    assert(o.subrange(0, 1).drop_last() =~= Seq::<u8>::empty());
}

// Three times the default solver budget of 10: a rejected variant of this body is searched for
// further failures, and one such search (review-leftover-bits-reset) needs between 6 and 8 on
// the CI platform, too close to 10. Not more: the search of another variant
// (plus-and-slash-swapped) runs for the whole budget, 6 s at 10, 26 s at 30 and 75 s at 50 on a
// fast x86-64 host, and the harness stops a prover call at 120 s.
#[verifier::rlimit(30)]
fn unbase64_bytes(s: &[u8]) -> (result: Vec<u8>)
    ensures
        result@.len() == 6 * sextets(s@).len() / 8,
        bytes_number(result@) == number(sextets(s@), 64) / p2(((6 * sextets(s@).len()) % 8) as int),
{
/* EXECUTABLE_BODY */
}

// The witnesses get a prover of their own: checked after a rejected body in the same solver,
// they ran out of its resource limit on one platform although they depend only on the contract.
#[verifier::spinoff_prover]
fn main() {
    let empty: [u8; 0] = [];
    let r = unbase64_bytes(&empty);
    assert(r@.len() == 0);
    // "YQ==" is "a"
    let a: [u8; 4] = [89, 81, 61, 61];
    let r = unbase64_bytes(&a);
    proof {
        assert(a@ =~= seq![89u8, 81, 61, 61]);
        lemma_a();
        lemma_p2_values();
        reveal_with_fuel(bytes_number, 2);
        assert(r@.len() == 1);
        assert(r@.drop_last() =~= Seq::<u8>::empty());
        assert(bytes_number(r@) == r@[0]);
        assert(1552int / 16 == 97);
        assert(r@[0] == 97u8);
    }
    assert(r@ =~= seq![97u8]);
    // "YWI=" is "ab"
    let ab: [u8; 4] = [89, 87, 73, 61];
    let r = unbase64_bytes(&ab);
    proof {
        assert(ab@ =~= seq![89u8, 87, 73, 61]);
        lemma_ab();
        lemma_p2_values();
        lemma_two_bytes(r@);
    }
    assert(r@ =~= seq![97u8, 98]);
    // "YnVpbGRpbmcK" is "building\n"
    let building: [u8; 12] = [89, 110, 86, 112, 98, 71, 82, 112, 98, 109, 99, 75];
    let r = unbase64_bytes(&building);
    proof {
        assert(building@ =~= building_text());
        lemma_building();
        lemma_p2_values();
        lemma_nine_bytes(r@);
    }
    assert(r@ =~= seq![98u8, 117, 105, 108, 100, 105, 110, 103, 10]);
    // "=\n" holds no digit
    let pad: [u8; 2] = [61, 10];
    let r = unbase64_bytes(&pad);
    assert(r@.len() == 0) by {
        reveal_with_fuel(sextets, 3);
        assert(pad@.drop_last().drop_last() =~= Seq::<u8>::empty());
        assert(pad@.drop_last() =~= seq![61u8]);
    }
}

}
