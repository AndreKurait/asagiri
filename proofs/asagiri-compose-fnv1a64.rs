use vstd::prelude::*;

verus! {

// FNV-1a, 64 bits: the offset basis, then for each byte in turn xor it in
// and multiply by the FNV prime modulo 2^64.
spec fn fnv(s: Seq<u8>) -> u64
    decreases s.len(),
{
    if s.len() == 0 {
        0xcbf2_9ce4_8422_2325u64
    } else {
        (fnv(s.drop_last()) ^ (s.last() as u64)).wrapping_mul(0x0100_0000_01b3u64)
    }
}

// The wrapping multiply in `fnv` is the product modulo 2^64.
proof fn lemma_wrapping_mul_is_mod(x: u64)
    ensures
        x.wrapping_mul(0x0100_0000_01b3u64) as int == (x as int * 0x0100_0000_01b3int) % 0x1_0000_0000_0000_0000int,
{
}

fn fnv1a64(bytes: &[u8]) -> (result: u64)
    ensures
        result == fnv(bytes@),
        bytes@.len() == 0 ==> result == 0xcbf2_9ce4_8422_2325u64,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let h = fnv1a64(&empty);
    assert(h == 0xcbf2_9ce4_8422_2325u64);
    let a: [u8; 1] = [b'a'];
    let h = fnv1a64(&a);
    assert(a@.drop_last() =~= Seq::<u8>::empty());
    assert(fnv(seq![97u8]) == 0xaf63_dc4c_8601_ec8cu64) by (compute);
    assert(a@ =~= seq![97u8]);
    assert(h == 0xaf63_dc4c_8601_ec8cu64);
    let lf: [u8; 2] = [b'a', b'\n'];
    let crlf: [u8; 3] = [b'a', b'\r', b'\n'];
    let h_lf = fnv1a64(&lf);
    let h_crlf = fnv1a64(&crlf);
    assert(fnv(seq![97u8, 10u8]) != fnv(seq![97u8, 13u8, 10u8])) by (compute);
    assert(lf@ =~= seq![97u8, 10u8]);
    assert(crlf@ =~= seq![97u8, 13u8, 10u8]);
    assert(h_lf != h_crlf);
}

}
