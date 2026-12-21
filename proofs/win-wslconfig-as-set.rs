use vstd::prelude::*;

verus! {

// The VM runs with what .wslconfig says, give or take the kernel's share:
// no more than the setting and at most a sixteenth (rounded down) under it.
spec fn shows_setting(running: int, set: int) -> bool {
    running <= set && running + set / 16 >= set
}

/* EXECUTABLE_ITEMS */
fn as_set(running_mib: u64, set_mib: u64) -> (result: u64)
    requires
        // u64::MAX >> 10: what a KiB count shifted right by 10 can be.
        running_mib <= 0x003f_ffff_ffff_ffff,
    ensures
        shows_setting(running_mib as int, set_mib as int) ==> result == set_mib,
        !shows_setting(running_mib as int, set_mib as int) ==> result as int % 1024 == 0,
        !shows_setting(running_mib as int, set_mib as int) ==> running_mib <= result < running_mib + 1024,
        result >= running_mib,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // WSL given 64 GB: Linux's MemTotal is 65843312 kB, 64300 MiB.
    let shown = as_set(64300, 65536);
    assert(shown == 65536);
    let shown = as_set(8000, 8192);
    assert(shown == 8192);
    // Given more, or less, than the setting now says: what it has, in whole GB.
    let shown = as_set(64300, 32768);
    assert(shown == 63 * 1024);
    let shown = as_set(16000, 65536);
    assert(shown == 16 * 1024);
    // A sixteenth under the setting exactly, and one MiB more under it.
    let shown = as_set(61440, 65536);
    assert(shown == 65536);
    let shown = as_set(61439, 65536);
    assert(shown == 61440);
    // Just over the setting, nothing, and the largest MemTotal.
    let shown = as_set(65537, 65536);
    assert(shown == 66560);
    let shown = as_set(0, 0);
    assert(shown == 0);
    let shown = as_set(0, 16);
    assert(shown == 0);
    let shown = as_set(1, 0);
    assert(shown == 1024);
    let shown = as_set(0x003f_ffff_ffff_ffff, u64::MAX);
    assert(shown == 0x40_0000_0000_0000);
    let shown = as_set(0x003f_ffff_ffff_ffff, 0x0043_ffff_ffff_fffe);
    assert(shown == 0x0043_ffff_ffff_fffe);
    let shown = as_set(0x003f_ffff_ffff_ffff, 0);
    assert(shown == 0x40_0000_0000_0000);
}

}
