use vstd::prelude::*;

verus! {

fn pack(ptr: i32, len: i32) -> (packed: i64)
    ensures
        // The high half is the pointer's 32 bits and the low half the length's:
        // a negative value is zero-extended and never reaches the other half.
        (packed as u64) >> 32u64 == ptr as u32,
        (packed as u64) & 0xFFFF_FFFFu64 == len as u32,
        // For the values the host packs (never negative) it is exactly ptr * 2^32 + len.
        0 <= ptr && 0 <= len ==> packed == ptr * 0x1_0000_0000 + len,
        0 <= ptr && 0 <= len ==> 0 <= packed,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let p = pack(0, 0);
    assert(p == 0);
    let p = pack(1, 2);
    assert(p == 0x1_0000_0002);
    let p = pack(i32::MAX, i32::MAX);
    assert(p == 0x7FFF_FFFF_7FFF_FFFF);
    let p = pack(5, -1);
    assert(((-1i32) as u32) == 0xFFFF_FFFFu32) by (bit_vector);
    assert((p as u64) >> 32u64 == 5);
    assert((p as u64) & 0xFFFF_FFFFu64 == 0xFFFF_FFFF);
    let p = pack(-1, 7);
    assert((p as u64) >> 32u64 == 0xFFFF_FFFF);
    assert((p as u64) & 0xFFFF_FFFFu64 == 7);
}

}
