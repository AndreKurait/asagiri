use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The first four bytes read big-endian.
spec fn word(b: Seq<u8>) -> int {
    b[0] * 0x1000000 + b[1] * 0x10000 + b[2] * 0x100 + b[3]
}

// The bytes or-ed together at their shifts are their big-endian value.
proof fn be_word(b0: u8, b1: u8, b2: u8, b3: u8)
    ensures
        ((b3 as u32) | (b2 as u32) << 8u32 | (b1 as u32) << 16u32 | (b0 as u32) << 24u32) as int
            == b0 as int * 0x1000000 + b1 as int * 0x10000 + b2 as int * 0x100 + b3 as int,
{
    assert(((b3 as u32) | (b2 as u32) << 8u32 | (b1 as u32) << 16u32 | (b0 as u32) << 24u32)
        == (b0 as u32) * 16777216u32 + (b1 as u32) * 65536u32 + (b2 as u32) * 256u32 + (b3 as u32)) by (bit_vector);
}

// Dropping the low 15 bits of any u32 is dividing it by 2^15, and leaves 17 bits.
proof fn top_bits()
    ensures
        forall|m: u32| #[trigger] (m >> 15u32) == m / 0x8000u32 && m >> 15u32 < 0x20000u32,
{
    assert forall|m: u32| #[trigger] (m >> 15u32) == m / 0x8000u32 && m >> 15u32 < 0x20000u32 by {
        assert(m >> 15u32 == m / 0x8000u32 && m >> 15u32 < 0x20000u32) by (bit_vector);
    }
}

fn hash4(b: &[u8]) -> (result: u32)
    requires
        b.len() >= 4,
    ensures
        result == ((word(b@) * 0x1e35a7bd) % 0x100000000) / 0x8000,
        result < 0x20000,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let zero: [u8; 4] = [0, 0, 0, 0];
    let h = hash4(&zero);
    assert(h == 0);
    let one: [u8; 4] = [0, 0, 0, 1];
    let h = hash4(&one);
    assert(h == 0x3c6b);
    let top: [u8; 4] = [255, 255, 255, 255];
    let h = hash4(&top);
    assert(h == 0x1c394);
    let longer: [u8; 5] = [0, 0, 0, 1, 9];
    let h = hash4(&longer);
    assert(h == 0x3c6b);
}

}
