use vstd::prelude::*;

verus! {

/// The engine's "no capabilities" mark: bit 63, past every capability.
spec fn no_caps() -> u64 {
    0x8000_0000_0000_0000u64
}

/// What `1u64 << 63` evaluates to, available wherever the shift appears.
mod mark {
    use vstd::prelude::*;

    verus! {

    pub broadcast proof fn lemma_mark_bit(shift: u64)
        requires
            shift == 63,
        ensures
            #[trigger] (1u64 << shift) == 0x8000_0000_0000_0000u64,
    {
        assert(1u64 << shift == 0x8000_0000_0000_0000u64) by (bit_vector)
            requires shift == 63u64;
    }

    }
}

broadcast use mark::lemma_mark_bit;

fn caps_mask(privileged: bool, keep: u64) -> (result: u64)
    ensures
        privileged ==> result == 0,
        !privileged && keep == 0 ==> result == no_caps(),
        !privileged && keep != 0 ==> result == keep,
        result == 0 <==> privileged,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let all = caps_mask(true, 2199023255551);
    assert(all == 0);
    let privileged_nothing_kept = caps_mask(true, 0);
    assert(privileged_nothing_kept == 0);
    let none = caps_mask(false, 0);
    assert(none == 9223372036854775808u64);
    let chown = caps_mask(false, 1);
    assert(chown == 1);
    let every = caps_mask(false, 2199023255551);
    assert(every == 2199023255551u64);
    let top = caps_mask(false, u64::MAX);
    assert(top == u64::MAX);
}

}
