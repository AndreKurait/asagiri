use vstd::prelude::*;

verus! {

fn bytes_free(blocks: u64, block_size: u64) -> (result: u64)
    ensures
        blocks * block_size <= u64::MAX ==> result == blocks * block_size,
        blocks * block_size > u64::MAX ==> result == u64::MAX,
        result <= blocks * block_size,
        blocks == 0 || block_size == 0 ==> result == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none = bytes_free(0, 4096);
    assert(none == 0);
    let no_size = bytes_free(u64::MAX, 0);
    assert(no_size == 0);
    let small = bytes_free(3, 4096);
    assert(small == 12288);
    let unlimited = bytes_free(u64::MAX / 2, 4096);
    assert(unlimited == u64::MAX);
    let all_ones = bytes_free(u64::MAX, 1);
    assert(all_ones == u64::MAX);
    let just_over = bytes_free(0x1_0000_0000, 0x1_0000_0000);
    assert(just_over == u64::MAX);
    let just_under = bytes_free(0x1_0000_0000, 0xFFFF_FFFF);
    assert(just_under == 0xFFFF_FFFF_0000_0000u64);
}

}
