use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The value `u32::from_le_bytes` reads from four bytes.
spec fn le32(b0: u8, b1: u8, b2: u8, b3: u8) -> u32 {
    (b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32)
}

// The value `u16::from_le_bytes` reads from two bytes.
spec fn le16(b0: u8, b1: u8) -> u16 {
    (b0 as u16) | ((b1 as u16) << 8u16)
}

proof fn le32_of_shifts(x: u32)
    ensures le32(x as u8, (x >> 8u32) as u8, (x >> 16u32) as u8, (x >> 24u32) as u8) == x,
{
    assert(((x as u8) as u32) | ((((x >> 8u32) as u8) as u32) << 8u32) | ((((x >> 16u32) as u8) as u32) << 16u32)
        | ((((x >> 24u32) as u8) as u32) << 24u32) == x) by (bit_vector);
}

proof fn le16_of_shifts(x: u16)
    ensures le16(x as u8, (x >> 8u16) as u8) == x,
{
    assert(((x as u8) as u16) | ((((x >> 8u16) as u8) as u16) << 8u16) == x) by (bit_vector);
}

// `as u32` keeps the low 32 bits.
proof fn truncate32(x: usize)
    ensures (x as u32) as int == x as int % 0x1_0000_0000,
{
    assert((x as u32) as u64 == (x as u64) % 0x1_0000_0000u64) by (bit_vector);
}

fn finish_frame(out: &mut [u8], start: usize, kind: u16)
    requires
        start as int + 6 <= old(out)@.len(),
    ensures
        final(out)@.len() == old(out)@.len(),
        le32(final(out)@[start as int], final(out)@[start + 1], final(out)@[start + 2], final(out)@[start + 3]) as int
            == (old(out)@.len() - start - 4) % 0x1_0000_0000,
        old(out)@.len() - start - 4 <= u32::MAX ==>
            le32(final(out)@[start as int], final(out)@[start + 1], final(out)@[start + 2], final(out)@[start + 3]) as int == old(out)@.len() - start - 4,
        le16(final(out)@[start + 4], final(out)@[start + 5]) == kind,
        forall|i: int| 0 <= i < final(out)@.len() && !(start <= i < start + 6) ==> final(out)@[i] == old(out)@[i],
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut empty: [u8; 6] = [0, 0, 0, 0, 0, 0];
    finish_frame(&mut empty, 0, 0x1234);
    assert(empty@.len() == 6);
    assert(empty@[0] == 2u8 && empty@[1] == 0u8 && empty@[2] == 0u8 && empty@[3] == 0u8) by {
        assert(le32(empty@[0], empty@[1], empty@[2], empty@[3]) == 2u32);
        let (b0, b1, b2, b3) = (empty@[0], empty@[1], empty@[2], empty@[3]);
        assert((b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32) == 2u32
            ==> b0 == 2u8 && b1 == 0u8 && b2 == 0u8 && b3 == 0u8) by (bit_vector);
    }
    assert(empty@[4] == 0x34u8 && empty@[5] == 0x12u8) by {
        let (b0, b1) = (empty@[4], empty@[5]);
        assert((b0 as u16) | ((b1 as u16) << 8u16) == 0x1234u16 ==> b0 == 0x34u8 && b1 == 0x12u8) by (bit_vector);
    }
    let mut after: [u8; 11] = [7, 9, 0, 0, 0, 0, 0, 0, 5, 6, 7];
    finish_frame(&mut after, 2, 3);
    assert(after@.len() == 11);
    assert(after@[0] == 7u8 && after@[1] == 9u8 && after@[8] == 5u8 && after@[10] == 7u8);
    assert(le32(after@[2], after@[3], after@[4], after@[5]) == 5u32);
    assert(le16(after@[6], after@[7]) == 3u16);
}

}
