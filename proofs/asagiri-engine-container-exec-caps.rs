use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

proof fn lemma_all_caps()
    ensures ALL_CAPS == 0x1ff_ffff_ffffu64,
{
    assert(!(0xffff_ffff_ffff_ffffu64 << 41u64) == 0x1ff_ffff_ffffu64) by (bit_vector);
}

fn container_exec_caps(privileged: bool, caps: u64) -> (result: u64)
    ensures
        privileged ==> result == ALL_CAPS,
        !privileged ==> result == caps,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof { lemma_all_caps(); }
    let all = container_exec_caps(true, 0);
    assert(all == 0x1ff_ffff_ffffu64);
    let all_anyway = container_exec_caps(true, 1);
    assert(all_anyway == 0x1ff_ffff_ffffu64);
    let own = container_exec_caps(false, 1);
    assert(own == 1);
    let default = container_exec_caps(false, 0);
    assert(default == 0);
}

}
