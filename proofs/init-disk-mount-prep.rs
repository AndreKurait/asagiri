use vstd::prelude::*;
use vstd::arithmetic::div_mod::*;

verus! {

/* EXECUTABLE_ITEMS */

// The device holds at least one more whole block than the file system has.
spec fn room_to_grow(bytes: u64, blocks: u64, block_size: u64) -> bool {
    (blocks as int + 1) * block_size as int <= bytes as int
}

// `target` is the number of whole blocks of `block_size` in `bytes`.
spec fn whole_blocks(bytes: u64, block_size: u64, target: u64) -> bool {
    &&& target as int * block_size as int <= bytes as int
    &&& (bytes as int) < (target as int + 1) * block_size as int
}

proof fn whole_blocks_fit(bytes: u64, blocks: u64, block_size: u64)
    requires
        block_size > 0,
    ensures
        whole_blocks(bytes, block_size, bytes / block_size),
        (bytes / block_size > blocks) == room_to_grow(bytes, blocks, block_size),
{
    let t = bytes as int / block_size as int;
    lemma_fundamental_div_mod(bytes as int, block_size as int);
    lemma_mod_bound(bytes as int, block_size as int);
    assert(t * block_size as int <= bytes as int) by (nonlinear_arith)
        requires
            bytes as int == block_size as int * t + bytes as int % block_size as int,
            0 <= bytes as int % block_size as int;
    assert((bytes as int) < (t + 1) * block_size as int) by (nonlinear_arith)
        requires
            bytes as int == block_size as int * t + bytes as int % block_size as int,
            (bytes as int % block_size as int) < block_size as int;
    if t > blocks as int {
        assert((blocks as int + 1) * block_size as int <= t * block_size as int) by (nonlinear_arith)
            requires
                blocks as int + 1 <= t,
                block_size > 0;
    } else {
        assert((t + 1) * block_size as int <= (blocks as int + 1) * block_size as int) by (nonlinear_arith)
            requires
                t <= blocks as int,
                block_size > 0;
    }
}

fn mount_prep(bytes: u64, blocks: u64, block_size: u64, has_errors: bool) -> (result: MountPrep)
    requires
        // parse_superblock gives 1024 <= block_size <= 65536 (init-disk-superblock-parse).
        block_size > 0,
    ensures
        // The full case split: the fast path only for a clean file system that
        // already spans every whole block of the device.
        result == MountPrep::Ready <==> !has_errors && !room_to_grow(bytes, blocks, block_size),
        result == MountPrep::Repair <==> has_errors && !room_to_grow(bytes, blocks, block_size),
        (result is Grow) <==> !has_errors && room_to_grow(bytes, blocks, block_size),
        (result is RepairAndGrow) <==> has_errors && room_to_grow(bytes, blocks, block_size),
        // A grow goes to exactly the device's whole blocks, more than now.
        match result {
            MountPrep::Grow(target) | MountPrep::RepairAndGrow(target) => {
                &&& whole_blocks(bytes, block_size, target)
                &&& target > blocks
            },
            _ => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        assert(16_777_216u64 / 4096u64 == 4096u64) by (compute);
        assert(33_554_432u64 / 4096u64 == 8192u64) by (compute);
        assert(16_781_311u64 / 4096u64 == 4096u64) by (compute);
        assert(0xffff_ffff_ffff_ffffu64 / 1024u64 == 0x003f_ffff_ffff_ffffu64) by (compute);
    }
    // 16 MiB of 4 KiB blocks, clean and full: the fast path.
    let clean = mount_prep(16_777_216, 4096, 4096, false);
    assert(clean == MountPrep::Ready);
    // A partial last block is no room to grow.
    let partial = mount_prep(16_781_311, 4096, 4096, false);
    assert(partial == MountPrep::Ready);
    let dirty = mount_prep(16_777_216, 4096, 4096, true);
    assert(dirty == MountPrep::Repair);
    // A file system larger than the device is not shrunk.
    let larger = mount_prep(16_777_216, 8192, 4096, false);
    assert(larger == MountPrep::Ready);
    // 32 MiB with 4096 blocks: one block short by 4096.
    let grow = mount_prep(33_554_432, 4096, 4096, false);
    assert(grow == MountPrep::Grow(8192));
    let both = mount_prep(33_554_432, 4096, 4096, true);
    assert(both == MountPrep::RepairAndGrow(8192));
    let one_more = mount_prep(16_777_216, 4095, 4096, false);
    assert(one_more == MountPrep::Grow(4096));
    let largest = mount_prep(u64::MAX, 0, 1024, true);
    assert(largest == MountPrep::RepairAndGrow(0x003f_ffff_ffff_ffff));
}

}
