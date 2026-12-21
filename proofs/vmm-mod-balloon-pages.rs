use vstd::prelude::*;

verus! {

fn balloon_pages(ram_bytes: u64, target: u64) -> (result: u32)
    ensures
        // The exact page count: the RAM above the target in whole 4 KiB pages, capped at u32::MAX.
        result as int == (if target >= ram_bytes { 0int } else if (ram_bytes - target) / 4096 <= u32::MAX as int {
            (ram_bytes - target) / 4096
        } else {
            u32::MAX as int
        }),
        // The balloon never asks for more memory than the guest was not granted.
        target <= ram_bytes ==> result as int * 4096 <= ram_bytes - target,
        target >= ram_bytes ==> result == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none = balloon_pages(0x4000_0000, 0x4000_0000);
    assert(none == 0);
    let above = balloon_pages(0x4000_0000, u64::MAX);
    assert(above == 0);
    let all = balloon_pages(0x4000_0000, 0);
    assert(all == 262144);
    let partial_page = balloon_pages(8192, 4097);
    assert(partial_page == 0);
    let one_page = balloon_pages(8192, 4096);
    assert(one_page == 1);
    let capped = balloon_pages(u64::MAX, 0);
    assert(capped == u32::MAX);
    // 16 TiB less one page is the largest uncapped request.
    let at_cap = balloon_pages(0xFFFF_FFFF_000, 0);
    assert(at_cap == u32::MAX);
    let below_cap = balloon_pages(0xFFFF_FFFF_000, 4096);
    assert(below_cap == u32::MAX - 1);
    let empty = balloon_pages(0, 0);
    assert(empty == 0);
}

}
