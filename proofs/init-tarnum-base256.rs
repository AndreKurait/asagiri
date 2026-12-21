use vstd::prelude::*;

verus! {

/// The big-endian value of a byte string.
spec fn be(s: Seq<u8>) -> int
    decreases s.len(),
{
    if s.len() == 0 {
        0
    } else {
        be(s.drop_last()) * 256 + s.last() as int
    }
}

/// 256 to the power `k`.
spec fn p256(k: nat) -> int
    decreases k,
{
    if k == 0 {
        1
    } else {
        256 * p256((k - 1) as nat)
    }
}

/// The digits the value is read from: for an 8-byte field its first byte
/// without the marker bit and the next ones up to `index`; for a longer
/// field its bytes from the last eight up to `index`.
spec fn digits(field: Seq<u8>, index: int) -> Seq<u8> {
    if field.len() == 8 {
        seq![(field[0] - 128) as u8] + field.subrange(1, index)
    } else {
        field.subrange(field.len() - 8, index)
    }
}

proof fn lemma_be_below(s: Seq<u8>)
    ensures
        0 <= be(s) < p256(s.len()),
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_be_below(s.drop_last());
    }
}

proof fn lemma_be_below_half(s: Seq<u8>)
    requires
        s.len() >= 1,
        s[0] < 128,
    ensures
        be(s) < 128 * p256((s.len() - 1) as nat),
    decreases s.len(),
{
    if s.len() == 1 {
        assert(s.drop_last().len() == 0);
    } else {
        lemma_be_below_half(s.drop_last());
    }
}

proof fn lemma_p256_grows(a: nat, b: nat)
    requires
        a <= b,
    ensures
        1 <= p256(a) <= p256(b),
    decreases b,
{
    if a < b {
        lemma_p256_grows(a, (b - 1) as nat);
    } else if a > 0 {
        lemma_p256_grows((a - 1) as nat, (a - 1) as nat);
    }
}

proof fn lemma_p256_7()
    ensures
        p256(7) == 0x100000000000000,
{
    reveal_with_fuel(p256, 8);
}

fn base256(field: &[u8]) -> (result: u64)
    requires
        field@.len() >= 8,
        field@[0] & 0x80 != 0,
    ensures
        field@.len() == 8 ==> result as int == be(seq![(field@[0] - 128) as u8] + field@.subrange(1, 8)),
        field@.len() > 8 ==> result as int == be(field@.subrange(field@.len() - 8, field@.len() as int)),
        field@.len() == 8 ==> result < 0x8000000000000000,
{
/* EXECUTABLE_BODY */
}

proof fn lemma_eight(a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8, h: u8)
    ensures
        be(seq![a, b, c, d, e, f, g, h]) == ((((((a as int * 256 + b) * 256 + c) * 256 + d) * 256 + e) * 256 + f) * 256 + g) * 256 + h,
{
    let s = seq![a, b, c, d, e, f, g, h];
    reveal_with_fuel(be, 9);
    assert(s.drop_last() =~= seq![a, b, c, d, e, f, g]);
    assert(seq![a, b, c, d, e, f, g].drop_last() =~= seq![a, b, c, d, e, f]);
    assert(seq![a, b, c, d, e, f].drop_last() =~= seq![a, b, c, d, e]);
    assert(seq![a, b, c, d, e].drop_last() =~= seq![a, b, c, d]);
    assert(seq![a, b, c, d].drop_last() =~= seq![a, b, c]);
    assert(seq![a, b, c].drop_last() =~= seq![a, b]);
    assert(seq![a, b].drop_last() =~= seq![a]);
    assert(seq![a].drop_last() =~= Seq::<u8>::empty());
}

fn main() {
    let short = [0x80u8, 0, 0, 0, 0, 0, 1, 0];
    proof {
        assert(short@[0] == 0x80u8);
        assert(0x80u8 & 0x80u8 != 0) by (bit_vector);
    }
    let r = base256(&short);
    proof {
        assert(seq![(short@[0] - 128) as u8] + short@.subrange(1, 8) =~= seq![0u8, 0, 0, 0, 0, 0, 1, 0]);
        lemma_eight(0, 0, 0, 0, 0, 0, 1, 0);
    }
    assert(r == 256);
    let size = [0x80u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 1];
    proof {
        assert(size@[0] == 0x80u8);
        assert(0x80u8 & 0x80u8 != 0) by (bit_vector);
    }
    let r = base256(&size);
    proof {
        assert(size@.subrange(4, 12) =~= seq![0u8, 0, 0, 0, 0, 0, 2, 1]);
        lemma_eight(0, 0, 0, 0, 0, 0, 2, 1);
    }
    assert(r == 513);
    let top = [0xffu8; 8];
    proof {
        assert(top@[0] == 0xffu8);
        assert(0xffu8 & 0x80u8 != 0) by (bit_vector);
    }
    let r = base256(&top);
    proof {
        assert(seq![(top@[0] - 128) as u8] + top@.subrange(1, 8) =~= seq![0x7fu8, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
        lemma_eight(0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff);
    }
    assert(r == 0x7fffffffffffffff);
    let full = [0xffu8; 12];
    proof {
        assert(full@[0] == 0xffu8);
        assert(0xffu8 & 0x80u8 != 0) by (bit_vector);
    }
    let r = base256(&full);
    proof {
        assert(full@.subrange(4, 12) =~= seq![0xffu8, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
        lemma_eight(0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff);
    }
    assert(r == 0xffffffffffffffff);
}

}
