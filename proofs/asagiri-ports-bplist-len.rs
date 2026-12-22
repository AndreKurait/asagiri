use vstd::prelude::*;

verus! {

/// The big-endian value of a byte sequence.
spec fn be(s: Seq<u8>) -> nat
    decreases s.len(),
{
    if s.len() == 0 { 0 } else { be(s.drop_last()) * 256 + s.last() as nat }
}

/// 256 to the power `i`.
spec fn p256(i: nat) -> nat
    decreases i,
{
    if i == 0 { 1 } else { 256 * p256((i - 1) as nat) }
}

/// The number of length bytes an integer marker with low nibble `k` has, when at most eight.
spec fn width(k: u8) -> int {
    if k == 0 { 1 } else if k == 1 { 2 } else if k == 2 { 4 } else { 8 }
}

proof fn lemma_p256_le_7(i: nat)
    requires i <= 7,
    ensures p256(i) <= 0x100_0000_0000_0000,
    decreases 7 - i,
{
    reveal_with_fuel(p256, 8);
    if i < 7 {
        lemma_p256_le_7((i + 1) as nat);
        assert(p256((i + 1) as nat) == 256 * p256(i));
    }
}

proof fn lemma_p256_le_8(i: nat)
    requires i <= 8,
    ensures p256(i) <= 0x1_0000_0000_0000_0000,
    decreases 8 - i,
{
    reveal_with_fuel(p256, 9);
    if i < 8 {
        lemma_p256_le_8((i + 1) as nat);
        assert(p256((i + 1) as nat) == 256 * p256(i));
    }
}

proof fn lemma_shift_or(v: u64, byte: u8)
    requires v < 0x100_0000_0000_0000u64,
    ensures (v << 8u64) | (byte as u64) == v * 256 + byte as u64,
{
    assert((v << 8u64) | (byte as u64) == v * 256 + byte as u64) by (bit_vector)
        requires v < 0x100_0000_0000_0000u64;
}

proof fn lemma_one_shl(k: u8)
    requires k < 16,
    ensures
        k <= 3 ==> (1usize << k) as int == width(k),
        k > 3 ==> (1usize << k) >= 16,
{
    assert(k == 0u8 ==> (1usize << k) == 1usize) by (bit_vector) requires k < 16u8;
    assert(k == 1u8 ==> (1usize << k) == 2usize) by (bit_vector) requires k < 16u8;
    assert(k == 2u8 ==> (1usize << k) == 4usize) by (bit_vector) requires k < 16u8;
    assert(k == 3u8 ==> (1usize << k) == 8usize) by (bit_vector) requires k < 16u8;
    assert(k > 3u8 ==> (1usize << k) >= 16usize) by (bit_vector) requires k < 16u8;
}

fn read_be_uint(b: &[u8]) -> (result: Option<usize>)
    ensures
        result is Some == (1 <= b@.len() <= 8),
        // The big-endian value, kept to the low bits a usize holds.
        result matches Some(v) ==> v == (be(b@) as u64) as usize,
        // All of it whenever it fits, so always on a 64-bit host.
        result matches Some(v) ==> (be(b@) <= usize::MAX ==> v as nat == be(b@)),
        result matches Some(v) ==> be(b@) < 0x1_0000_0000_0000_0000,
{
/* EXECUTABLE_BODY:read */
}

fn bplist_len(buf: &[u8], pos: usize, low: u8, read: impl Fn(&[u8]) -> Option<usize>) -> (result: Option<(usize, usize)>)
    requires
        // True of every Rust slice; Verus does not know it of a slice it has not measured.
        buf@.len() <= usize::MAX,
        forall|s: &[u8]| #[trigger] read.requires((s,)),
        forall|s: &[u8], r: Option<usize>| #[trigger] read.ensures((s,), r) ==>
            (r is Some == (1 <= s@.len() <= 8)) && (r matches Some(v) ==> v == (be(s@) as u64) as usize),
    ensures
        // A low nibble below 15 is the length; the contents start at pos.
        low != 0x0f ==> result == Some((low as usize, pos)),
        // At 15, a length exists exactly for an integer marker at pos of at most
        // eight bytes that all lie inside buf.
        low == 0x0f ==> (result is Some == (pos < buf@.len() && (buf@[pos as int] >> 4u8) == 1u8
            && (buf@[pos as int] & 0x0fu8) <= 3 && pos as int + 1 + width(buf@[pos as int] & 0x0fu8) <= buf@.len())),
        // It is their big-endian value, and the contents start right after them.
        low == 0x0f ==> (result matches Some((len, end)) ==>
            end as int == pos as int + 1 + width(buf@[pos as int] & 0x0fu8) && end <= buf@.len()
            && len == (be(buf@.subrange(pos as int + 1, end as int)) as u64) as usize),
{
/* EXECUTABLE_BODY:len */
}

fn main() {
    proof { reveal_with_fuel(be, 9); }
    let one: [u8; 1] = [0x2a];
    let a = read_be_uint(&one);
    assert(one@.drop_last() =~= Seq::<u8>::empty());
    assert(a == Some(42usize));
    let two: [u8; 2] = [0x01, 0x02];
    let b = read_be_uint(&two);
    assert(two@.drop_last() =~= seq![1u8]);
    assert(seq![1u8].drop_last() =~= Seq::<u8>::empty());
    assert(b == Some(258usize));
    let nine: [u8; 9] = [0; 9];
    let c = read_be_uint(&nine);
    assert(c is None);
    let empty: [u8; 0] = [];
    let d = read_be_uint(&empty);
    assert(d is None);

    // A short length is the nibble itself.
    let e = bplist_len(&empty, 7, 3, read_be_uint);
    assert(e == Some((3usize, 7usize)));
    // 0x10 0x05: a one-byte length 5, contents at 3.
    let buf: [u8; 4] = [0x5f, 0x10, 0x05, 0x00];
    proof { assert((0x10u8 >> 4u8) == 1u8 && (0x10u8 & 0x0fu8) == 0u8) by (bit_vector); }
    let f = bplist_len(&buf, 1, 0x0f, read_be_uint);
    assert(buf@.subrange(2, 3) =~= seq![5u8]);
    assert(seq![5u8].drop_last() =~= Seq::<u8>::empty());
    assert(f == Some((5usize, 3usize)));
    // 0x11 needs two bytes; only one is there.
    let short: [u8; 3] = [0x5f, 0x11, 0x05];
    proof { assert((0x11u8 >> 4u8) == 1u8 && (0x11u8 & 0x0fu8) == 1u8) by (bit_vector); }
    let g = bplist_len(&short, 1, 0x0f, read_be_uint);
    assert(g is None);
    // Not an integer marker, and a marker past the end.
    proof { assert((0x05u8 >> 4u8) == 0u8) by (bit_vector); }
    let h = bplist_len(&buf, 2, 0x0f, read_be_uint);
    assert(h is None);
    let i = bplist_len(&buf, 4, 0x0f, read_be_uint);
    assert(i is None);
    let j = bplist_len(&buf, usize::MAX, 0x0f, read_be_uint);
    assert(j is None);
}

}
