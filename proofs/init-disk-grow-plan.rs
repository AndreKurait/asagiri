use vstd::prelude::*;
use vstd::arithmetic::div_mod::*;

verus! {

/* EXECUTABLE_ITEMS */

fn grow_plan(bytes: u64, current: u64, block_size: u64, sparse_super2: bool) -> (result: GrowPlan)
    ensures
        // A zero block size never divides.
        block_size == 0 ==> result == GrowPlan::InvalidBlockCount,
        // The full case split on the device's whole blocks.
        block_size > 0 && (current == 0 || current > bytes / block_size) ==> result == GrowPlan::InvalidBlockCount,
        block_size > 0 && current > 0 && current == bytes / block_size ==> result == GrowPlan::Unchanged,
        block_size > 0 && current > 0 && current < bytes / block_size && sparse_super2 ==> result == GrowPlan::NeedsOffline,
        block_size > 0 && current > 0 && current < bytes / block_size && !sparse_super2
            ==> result == GrowPlan::Resize(bytes / block_size),
        // A resize only grows, to the most whole blocks that fit the device.
        match result {
            GrowPlan::Resize(blocks) => {
                &&& 0 < current < blocks
                &&& blocks as int * block_size as int <= bytes as int
                &&& (bytes as int) < (blocks as int + 1) * block_size as int
            },
            _ => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        assert(1_073_741_824u64 / 4096u64 == 262_144u64) by (compute);
        assert(1_073_745_919u64 / 4096u64 == 262_144u64) by (compute);
        assert(0xffff_ffff_ffff_ffffu64 / 1024u64 == 0x003f_ffff_ffff_ffffu64) by (compute);
    }
    let zero_size = grow_plan(1_073_741_824, 1, 0, false);
    assert(zero_size == GrowPlan::InvalidBlockCount);
    let empty = grow_plan(1_073_741_824, 0, 4096, false);
    assert(empty == GrowPlan::InvalidBlockCount);
    // 1 GiB of 4 KiB blocks is 262144 blocks.
    let beyond = grow_plan(1_073_741_824, 262_145, 4096, false);
    assert(beyond == GrowPlan::InvalidBlockCount);
    let full = grow_plan(1_073_741_824, 262_144, 4096, true);
    assert(full == GrowPlan::Unchanged);
    // A partial last block does not count.
    let partial = grow_plan(1_073_745_919, 262_144, 4096, false);
    assert(partial == GrowPlan::Unchanged);
    let offline = grow_plan(1_073_741_824, 262_143, 4096, true);
    assert(offline == GrowPlan::NeedsOffline);
    let online = grow_plan(1_073_741_824, 1, 4096, false);
    assert(online == GrowPlan::Resize(262_144));
    let largest = grow_plan(u64::MAX, 1, 1024, false);
    assert(largest == GrowPlan::Resize(0x003f_ffff_ffff_ffff));
}

}
