use vstd::prelude::*;

verus! {

proof fn lemma_le(b0: u32, b1: u32, b2: u32, b3: u32)
    requires b0 < 256, b1 < 256, b2 < 256, b3 < 256,
    ensures (b0 | (b1 << 8u32) | (b2 << 16u32) | (b3 << 24u32)) as int
        == b0 as int + b1 as int * 0x100 + b2 as int * 0x1_0000 + b3 as int * 0x100_0000,
{
    assert((b0 | (b1 << 8u32) | (b2 << 16u32) | (b3 << 24u32)) == b0 + b1 * 0x100 + b2 * 0x1_0000 + b3 * 0x100_0000) by (bit_vector)
        requires b0 < 256, b1 < 256, b2 < 256, b3 < 256;
}

proof fn lemma_be(b0: u32, b1: u32, b2: u32, b3: u32)
    requires b0 < 256, b1 < 256, b2 < 256, b3 < 256,
    ensures ((b0 << 24u32) | (b1 << 16u32) | (b2 << 8u32) | b3) as int
        == b0 as int * 0x100_0000 + b1 as int * 0x1_0000 + b2 as int * 0x100 + b3 as int,
{
    assert(((b0 << 24u32) | (b1 << 16u32) | (b2 << 8u32) | b3) == b0 * 0x100_0000 + b1 * 0x1_0000 + b2 * 0x100 + b3) by (bit_vector)
        requires b0 < 256, b1 < 256, b2 < 256, b3 < 256;
}

fn read_u32_raw(bytes: &[u8], le: bool) -> (result: u32)
    requires
        // Every caller passes the 4 bytes `Reader::take(4)` returned.
        bytes@.len() == 4,
    ensures
        // Little-endian: the first byte is the least significant.
        le ==> result as int == bytes@[0] as int + bytes@[1] as int * 0x100 + bytes@[2] as int * 0x1_0000 + bytes@[3] as int * 0x100_0000,
        // Big-endian: the first byte is the most significant.
        !le ==> result as int == bytes@[0] as int * 0x100_0000 + bytes@[1] as int * 0x1_0000 + bytes@[2] as int * 0x100 + bytes@[3] as int,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let one: &[u8] = &[1, 0, 0, 0];
    let le_one = read_u32_raw(one, true);
    assert(le_one == 1);
    let be_big = read_u32_raw(one, false);
    assert(be_big == 0x0100_0000u32);
    let mixed: &[u8] = &[0x12, 0x34, 0x56, 0x78];
    let le_mixed = read_u32_raw(mixed, true);
    assert(le_mixed == 0x7856_3412u32);
    let be_mixed = read_u32_raw(mixed, false);
    assert(be_mixed == 0x1234_5678u32);
    let all: &[u8] = &[255, 255, 255, 255];
    let le_all = read_u32_raw(all, true);
    assert(le_all == u32::MAX);
    let zero: &[u8] = &[0, 0, 0, 0];
    let be_zero = read_u32_raw(zero, false);
    assert(be_zero == 0);
}

}
