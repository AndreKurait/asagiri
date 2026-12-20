use vstd::prelude::*;

verus! {

/// The set a CRI exec chooses from: the container's, or the default set when the container's is 0.
spec fn chosen_set(container: u64, default: u64) -> u64 {
    if container == 0 { default } else { container }
}

fn exec_caps_within(container: u64, asked: Option<u64>, default: u64) -> (result: u64)
    ensures
        asked is None ==> result == container,
        forall|c: u64| asked == Some(c) && (c & chosen_set(container, default) & 0x7fff_ffff_ffff_ffffu64) != 0
            ==> result == c & chosen_set(container, default) & 0x7fff_ffff_ffff_ffffu64,
        forall|c: u64| asked == Some(c) && (c & chosen_set(container, default) & 0x7fff_ffff_ffff_ffffu64) == 0
            ==> result == 0x8000_0000_0000_0000u64,
        asked is Some ==> result != 0,
        asked is Some ==> result == 0x8000_0000_0000_0000u64
            || (result & !chosen_set(container, default) == 0 && result & 0x8000_0000_0000_0000u64 == 0),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let kept = exec_caps_within(1, None, 0xa80425fb);
    assert(kept == 1);
    let default_kept = exec_caps_within(0, None, 0xa80425fb);
    assert(default_kept == 0);
    // SYS_ADMIN (bit 21) from a privileged container's set.
    let within_all = exec_caps_within(0x1ff_ffff_ffff, Some(0x20_0000), 0xa80425fb);
    assert((0x20_0000u64 & 0x1ff_ffff_ffffu64 & 0x7fff_ffff_ffff_ffffu64) == 0x20_0000u64) by (bit_vector);
    assert(within_all == 0x20_0000u64);
    let none = exec_caps_within(1, Some(0x20_0000), 0xa80425fb);
    assert((0x20_0000u64 & 1u64 & 0x7fff_ffff_ffff_ffffu64) == 0) by (bit_vector);
    assert(none == 0x8000_0000_0000_0000u64);
    let not_default = exec_caps_within(0, Some(0x20_0000), 0xa80425fb);
    assert((0x20_0000u64 & 0xa80425fbu64 & 0x7fff_ffff_ffff_ffffu64) == 0) by (bit_vector);
    assert(not_default == 0x8000_0000_0000_0000u64);
    let only_none_bit = exec_caps_within(u64::MAX, Some(0x8000_0000_0000_0000), 0);
    assert((0x8000_0000_0000_0000u64 & u64::MAX & 0x7fff_ffff_ffff_ffffu64) == 0) by (bit_vector);
    assert(only_none_bit == 0x8000_0000_0000_0000u64);
    let chown = exec_caps_within(0, Some(1), 0xa80425fb);
    assert((1u64 & 0xa80425fbu64 & 0x7fff_ffff_ffff_ffffu64) == 1) by (bit_vector);
    assert(chown == 1);
}

}
