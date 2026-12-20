use vstd::prelude::*;

verus! {

// The four big-endian bytes of `n` (what `u32::to_be_bytes` gives).
spec fn be4(n: u32) -> Seq<u8> {
    seq![(n / 16777216) as u8, (n / 65536 % 256) as u8, (n / 256 % 256) as u8, (n % 256) as u8]
}

// The number four bytes are, most significant first.
spec fn be32(b: Seq<u8>) -> int {
    b[0] as int * 16777216 + b[1] as int * 65536 + b[2] as int * 256 + b[3] as int
}

// The shifts the body uses pick the bytes of be4, and be4 reads back as n.
proof fn be4_bytes(n: u32)
    ensures
        (n >> 24u32) as u8 == be4(n)[0],
        (n >> 16u32) as u8 == be4(n)[1],
        (n >> 8u32) as u8 == be4(n)[2],
        n as u8 == be4(n)[3],
        be32(be4(n)) == n as int,
{
    assert(((n >> 24u32) as u8) == ((n / 16777216u32) as u8)) by (bit_vector);
    assert(((n >> 16u32) as u8) == ((n / 65536u32 % 256u32) as u8)) by (bit_vector);
    assert(((n >> 8u32) as u8) == ((n / 256u32 % 256u32) as u8)) by (bit_vector);
    assert((n as u8) == ((n % 256u32) as u8)) by (bit_vector);
    assert(n / 16777216u32 < 256u32) by (bit_vector);
    assert((n / 16777216u32) * 16777216u32 + (n / 65536u32 % 256u32) * 65536u32 + (n / 256u32 % 256u32) * 256u32 + n % 256u32 == n) by (bit_vector);
}

fn put_string(out: &mut Vec<u8>, s: &[u8])
    ensures
        final(out)@ == old(out)@ + be4(s@.len() as u32) + s@,
        s@.len() <= u32::MAX ==> be32(final(out)@.subrange(old(out)@.len() as int, old(out)@.len() + 4int)) == s@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut out: Vec<u8> = Vec::new();
    out.push(9);
    put_string(&mut out, &[1u8, 2, 3]);
    proof {
        reveal_with_fuel(be4, 1);
    }
    assert(be4(3u32) =~= seq![0u8, 0, 0, 3]);
    assert(out@ =~= seq![9u8, 0, 0, 0, 3, 1, 2, 3]);
    let empty: [u8; 0] = [];
    let mut out: Vec<u8> = Vec::new();
    put_string(&mut out, &empty);
    assert(be4(0u32) =~= seq![0u8, 0, 0, 0]);
    assert(out@ =~= seq![0u8, 0, 0, 0]);
    let big = [7u8; 300];
    let mut out: Vec<u8> = Vec::new();
    put_string(&mut out, &big);
    assert(be4(300u32) =~= seq![0u8, 0, 1, 44]);
    assert(out@.subrange(0, 4) =~= seq![0u8, 0, 1, 44]);
}

}
