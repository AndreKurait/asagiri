use vstd::prelude::*;

verus! {

// `packed as u64` is the two's complement bit pattern (Verus fixes its value
// for negative inputs only inside bit-vector reasoning; the witnesses show it).
fn unpack(packed: i64) -> (halves: (usize, usize))
    ensures
        halves.0 == (packed as u64) >> 32u64,
        halves.1 == (packed as u64) & 0xFFFF_FFFFu64,
        halves.0 <= u32::MAX,
        halves.1 <= u32::MAX,
        halves.0 * 0x1_0000_0000 + halves.1 == packed as u64,
        0 <= packed ==> halves.0 * 0x1_0000_0000 + halves.1 == packed,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let h = unpack(0);
    assert(h.0 == 0 && h.1 == 0);
    let h = unpack(0x1_0000_0002);
    assert(h.0 == 1 && h.1 == 2);
    let h = unpack(0x7FFF_FFFF_FFFF_FFFF);
    assert(h.0 == 0x7FFF_FFFF && h.1 == 0xFFFF_FFFF);
    let h = unpack(-1);
    assert(((-1i64) as u64) == 0xFFFF_FFFF_FFFF_FFFFu64) by (bit_vector);
    assert(h.0 == u32::MAX && h.1 == u32::MAX);
    let h = unpack(i64::MIN);
    assert((i64::MIN as u64) == 0x8000_0000_0000_0000u64) by (bit_vector);
    assert(h.0 == 0x8000_0000 && h.1 == 0);
}

}
