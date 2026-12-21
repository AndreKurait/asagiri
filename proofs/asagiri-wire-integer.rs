use vstd::prelude::*;

verus! {

// The bytes of the shortest base-128 encoding of v, least significant first.
spec fn enc(v: nat) -> Seq<u8>
    decreases v,
{
    if v < 128 { seq![v as u8] } else { seq![(v % 128 + 128) as u8] + enc(v / 128) }
}

// The base-128 value of bytes, least significant first: each byte's low seven bits.
spec fn value_of(s: Seq<u8>) -> int
    decreases s.len(),
{
    if s.len() == 0 { 0 } else { s[0] as int % 128 + 128 * value_of(s.drop_first()) }
}

// 128 to the k.
spec fn p128(k: nat) -> int
    decreases k,
{
    if k == 0 { 1 } else { 128 * p128((k - 1) as nat) }
}

proof fn lemma_enc(v: nat)
    ensures
        enc(v).len() >= 1,
        enc(v).last() < 128,
        forall|i: int| 0 <= i < enc(v).len() - 1 ==> #[trigger] enc(v)[i] >= 128,
        value_of(enc(v)) == v,
        forall|k: nat| k >= 1 && v < p128(k) ==> enc(v).len() <= k,
    decreases v,
{
    if v >= 128 {
        lemma_enc(v / 128);
        let rest = enc(v / 128);
        let s = seq![(v % 128 + 128) as u8] + rest;
        assert(s.drop_first() =~= rest);
        assert(enc(v) == s);
        assert(s[0] as int % 128 == v % 128);
        assert(value_of(s) == s[0] as int % 128 + 128 * value_of(rest));
        assert(v == v % 128 + 128 * (v / 128));
        assert forall|i: int| 0 <= i < s.len() - 1 implies #[trigger] s[i] >= 128 by {
            if i > 0 { assert(s[i] == rest[i - 1]); }
        }
        assert forall|k: nat| k >= 1 && v < p128(k) implies enc(v).len() <= k by {
            if k == 1 {
                assert(p128(1) == 128) by { reveal_with_fuel(p128, 2); };
            } else {
                let j = (k - 1) as nat;
                assert(p128(k) == 128 * p128(j));
                assert(v / 128 < p128(j)) by (nonlinear_arith)
                    requires v < 128 * p128(j), v == v % 128 + 128 * (v / 128), v % 128 >= 0;
            }
        }
    } else {
        assert(enc(v).drop_first() =~= Seq::<u8>::empty());
        assert(v as u8 as int == v);
        assert(value_of(Seq::<u8>::empty()) == 0);
        assert(value_of(enc(v)) == enc(v)[0] as int % 128 + 128 * value_of(enc(v).drop_first()));
    }
}

proof fn lemma_byte(value: u64)
    ensures
        ((value as u8 & 127u8) | 128u8) as int == value as int % 128 + 128,
        (value >> 7u64) as int == value as int / 128,
        value < 128 ==> value as u8 as int == value as int,
{
    assert(((value as u8 & 127u8) | 128u8) == (value % 128 + 128) as u8) by (bit_vector);
    assert((value >> 7u64) == value / 128) by (bit_vector);
}

fn integer(output: &mut Vec<u8>, mut value: u64)
    ensures
        // Exactly the shortest encoding is appended; the bytes before stay.
        final(output)@ == old(output)@ + enc(value as nat),
        // 1 to 10 bytes, all but the last with the continuation bit.
        1 <= enc(value as nat).len() <= 10,
        enc(value as nat).last() < 128,
        forall|i: int| 0 <= i < enc(value as nat).len() - 1 ==> #[trigger] enc(value as nat)[i] >= 128,
        // Read back, the appended bytes are the value.
        value_of(enc(value as nat)) == value,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut out: Vec<u8> = Vec::new();
    out.push(9);
    integer(&mut out, 0);
    assert(enc(0) =~= seq![0u8]);
    assert(out@ =~= seq![9u8, 0u8]);
    let mut out: Vec<u8> = Vec::new();
    integer(&mut out, 127);
    assert(enc(127) =~= seq![127u8]);
    assert(out@ =~= seq![127u8]);
    let mut out: Vec<u8> = Vec::new();
    integer(&mut out, 128);
    assert(enc(1) =~= seq![1u8]);
    assert(enc(128) =~= seq![128u8, 1u8]);
    assert(out@ =~= seq![128u8, 1u8]);
    let mut out: Vec<u8> = Vec::new();
    integer(&mut out, 300);
    assert(enc(2) =~= seq![2u8]);
    assert(enc(300) =~= seq![0xacu8, 2u8]);
    assert(out@ =~= seq![0xacu8, 2u8]);
    let mut out: Vec<u8> = Vec::new();
    integer(&mut out, u64::MAX);
    assert(out@ =~= enc(u64::MAX as nat));
    assert(value_of(out@) == u64::MAX && out@.len() <= 10 && out@.last() < 128);
}

}
