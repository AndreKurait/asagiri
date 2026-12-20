use vstd::prelude::*;

verus! {

// The big-endian number in the eight bytes of `s` from `o`.
spec fn be8(s: Seq<u8>, o: int) -> int {
    s[o] as int * 0x100_0000_0000_0000 + s[o + 1] as int * 0x1_0000_0000_0000
        + s[o + 2] as int * 0x100_0000_0000 + s[o + 3] as int * 0x1_0000_0000
        + s[o + 4] as int * 0x100_0000 + s[o + 5] as int * 0x1_0000
        + s[o + 6] as int * 0x100 + s[o + 7] as int
}

// A u64 is the sum of its eight bytes, most significant first.
proof fn lemma_split(g: u64)
    ensures
        g as int == ((g >> 56u64) as u8) as int * 0x100_0000_0000_0000 + ((g >> 48u64) as u8) as int * 0x1_0000_0000_0000
            + ((g >> 40u64) as u8) as int * 0x100_0000_0000 + ((g >> 32u64) as u8) as int * 0x1_0000_0000
            + ((g >> 24u64) as u8) as int * 0x100_0000 + ((g >> 16u64) as u8) as int * 0x1_0000
            + ((g >> 8u64) as u8) as int * 0x100 + (g as u8) as int,
{
    let b0 = ((g >> 56u64) as u8) as u64;
    let b1 = ((g >> 48u64) as u8) as u64;
    let b2 = ((g >> 40u64) as u8) as u64;
    let b3 = ((g >> 32u64) as u8) as u64;
    let b4 = ((g >> 24u64) as u8) as u64;
    let b5 = ((g >> 16u64) as u8) as u64;
    let b6 = ((g >> 8u64) as u8) as u64;
    let b7 = (g as u8) as u64;
    assert(b0 == (g >> 56u64) & 0xff && b1 == (g >> 48u64) & 0xff && b2 == (g >> 40u64) & 0xff && b3 == (g >> 32u64) & 0xff
        && b4 == (g >> 24u64) & 0xff && b5 == (g >> 16u64) & 0xff && b6 == (g >> 8u64) & 0xff && b7 == g & 0xff) by (bit_vector)
        requires
            b0 == ((g >> 56u64) as u8) as u64, b1 == ((g >> 48u64) as u8) as u64, b2 == ((g >> 40u64) as u8) as u64,
            b3 == ((g >> 32u64) as u8) as u64, b4 == ((g >> 24u64) as u8) as u64, b5 == ((g >> 16u64) as u8) as u64,
            b6 == ((g >> 8u64) as u8) as u64, b7 == (g as u8) as u64;
    assert(g == b0 * 0x100_0000_0000_0000 + b1 * 0x1_0000_0000_0000 + b2 * 0x100_0000_0000 + b3 * 0x1_0000_0000
        + b4 * 0x100_0000 + b5 * 0x1_0000 + b6 * 0x100 + b7) by (bit_vector)
        requires
            b0 == (g >> 56u64) & 0xff, b1 == (g >> 48u64) & 0xff, b2 == (g >> 40u64) & 0xff, b3 == (g >> 32u64) & 0xff,
            b4 == (g >> 24u64) & 0xff, b5 == (g >> 16u64) & 0xff, b6 == (g >> 8u64) & 0xff, b7 == g & 0xff;
}

fn encode_fh(generation: u64, i: u64) -> (result: [u8; 16])
    ensures
        // Bytes 0..8: the generation, big-endian.
        be8(result@, 0) == generation,
        // Bytes 8..16: the index, big-endian.
        be8(result@, 8) == i,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let root = encode_fh(u64::MAX, 0);
    assert(root[0] == 0xff && root[7] == 0xff && root[8] == 0 && root[15] == 0);
    let first = encode_fh(0, 1);
    assert(first[0] == 0 && first[7] == 0 && first[14] == 0 && first[15] == 1);
    let mixed = encode_fh(0x0102_0304_0506_0708, 0x1122_3344_5566_7788);
    assert(mixed[0] == 1 && mixed[7] == 8 && mixed[8] == 0x11 && mixed[15] == 0x88);
}

}
