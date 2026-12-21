use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn past_capacity(off: u64, len: u64, capacity_sectors: u64) -> (result: bool)
    ensures
        // A sector is 512 bytes.
        SECTOR_SIZE == 512,
        // For every image whose byte size fits a u64 (the capacity is the file length / 512),
        // a segment is refused exactly when its true end lies past the image end.
        capacity_sectors * 512 <= u64::MAX ==> (result <==> off + len > capacity_sectors * 512),
        // So an accepted segment ends inside the image and `off + len` cannot overflow.
        capacity_sectors * 512 <= u64::MAX && !result ==> off + len <= capacity_sectors * 512 <= u64::MAX,
        // A capacity too large for a byte count in u64 refuses nothing.
        capacity_sectors * 512 > u64::MAX ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // A 1 MiB image: 2048 sectors.
    let whole = past_capacity(0, 0x10_0000, 2048);
    assert(!whole);
    let last_byte = past_capacity(0xF_FFFF, 1, 2048);
    assert(!last_byte);
    let one_past = past_capacity(0xF_FFFF, 2, 2048);
    assert(one_past);
    let empty_at_end = past_capacity(0x10_0000, 0, 2048);
    assert(!empty_at_end);
    // A sector number whose byte offset saturates to u64::MAX.
    let huge_sector = past_capacity(u64::MAX, 0, 2048);
    assert(huge_sector);
    // An offset plus a 4 GiB descriptor that would wrap past u64::MAX.
    let wraps = past_capacity(u64::MAX - 0xFFFF_FFFE, 0xFFFF_FFFF, 2048);
    assert(wraps);
    let empty_image = past_capacity(0, 1, 0);
    assert(empty_image);
    let unbounded = past_capacity(u64::MAX, u64::MAX, u64::MAX);
    assert(!unbounded);
}

}
