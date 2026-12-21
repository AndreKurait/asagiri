use vstd::prelude::*;

verus! {

// The four big-endian bytes of `n` (what `u32::to_be_bytes` gives).
spec fn be4(n: u32) -> Seq<u8> {
    seq![(n / 16777216) as u8, (n / 65536 % 256) as u8, (n / 256 % 256) as u8, (n % 256) as u8]
}

// `k` zero bytes.
spec fn zeros(k: int) -> Seq<u8> {
    Seq::new(k as nat, |i: int| 0u8)
}

// How many zero bytes take a buffer of `len` bytes to a multiple of four.
#[verifier::opaque]
spec fn pad_for(len: int) -> int {
    (4 - len % 4) % 4
}

// The padding is at most three bytes and ends on a multiple of four.
proof fn lemma_end(len: int)
    requires
        len >= 0,
    ensures
        0 <= pad_for(len) <= 3,
        (len + pad_for(len)) % 4 == 0,
{
    reveal(pad_for);
}

// Four aligned bytes before do not change the padding.
proof fn lemma_aligned(before: int, len: int)
    requires
        before >= 0,
        len >= 0,
        before % 4 == 0,
    ensures
        pad_for(before + 4 + len) == pad_for(len),
{
    reveal(pad_for);
    assert((before + 4 + len) % 4 == len % 4) by (nonlinear_arith)
        requires
            before >= 0,
            len >= 0,
            before % 4 == 0;
}

proof fn be4_bytes(n: u32)
    ensures
        (n >> 24u32) as u8 == be4(n)[0],
        (n >> 16u32) as u8 == be4(n)[1],
        (n >> 8u32) as u8 == be4(n)[2],
        n as u8 == be4(n)[3],
{
    assert(((n >> 24u32) as u8) == ((n / 16777216u32) as u8)) by (bit_vector);
    assert(((n >> 16u32) as u8) == ((n / 65536u32 % 256u32) as u8)) by (bit_vector);
    assert(((n >> 8u32) as u8) == ((n / 256u32 % 256u32) as u8)) by (bit_vector);
    assert((n as u8) == ((n % 256u32) as u8)) by (bit_vector);
}

fn put_opaque(out: &mut Vec<u8>, v: &[u8])
    ensures
        // The length word (truncated to 32 bits, as `as u32` does), the bytes, then the padding.
        final(out)@ == old(out)@ + be4(v@.len() as u32) + v@ + zeros(pad_for((old(out)@.len() + 4 + v@.len()) as int)),
        // The reply ends on a multiple of four bytes.
        final(out)@.len() % 4 == 0,
        // At most three padding bytes.
        final(out)@.len() <= old(out)@.len() + 4 + v@.len() + 3,
        // On an aligned reply, the padding is what the bytes need alone.
        old(out)@.len() % 4 == 0 ==> final(out)@.len() == old(out)@.len() + 4 + v@.len() + pad_for(v@.len() as int),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal(pad_for);
    }
    let mut out: Vec<u8> = Vec::new();
    put_opaque(&mut out, &[b'a', b'b', b'c', b'd', b'e']);
    proof {
        assert(be4(5u32) =~= seq![0u8, 0, 0, 5]);
        assert(zeros(3) =~= seq![0u8, 0, 0]);
    }
    assert(out@ =~= seq![0u8, 0, 0, 5, b'a', b'b', b'c', b'd', b'e', 0, 0, 0]);
    let empty: [u8; 0] = [];
    let mut out: Vec<u8> = Vec::new();
    put_opaque(&mut out, &empty);
    proof {
        assert(be4(0u32) =~= seq![0u8, 0, 0, 0]);
        assert(zeros(0) =~= Seq::<u8>::empty());
    }
    assert(out@ =~= seq![0u8, 0, 0, 0]);
    let mut out: Vec<u8> = Vec::new();
    put_opaque(&mut out, &[1u8, 2, 3, 4]);
    proof {
        assert(be4(4u32) =~= seq![0u8, 0, 0, 4]);
        assert(zeros(0) =~= Seq::<u8>::empty());
    }
    assert(out@ =~= seq![0u8, 0, 0, 4, 1, 2, 3, 4]);
    // Not aligned: the padding is for the whole reply.
    let mut out: Vec<u8> = Vec::new();
    out.push(9);
    put_opaque(&mut out, &[7u8]);
    proof {
        assert(be4(1u32) =~= seq![0u8, 0, 0, 1]);
        assert(zeros(2) =~= seq![0u8, 0]);
    }
    assert(out@ =~= seq![9u8, 0, 0, 0, 1, 7, 0, 0]);
}

}
