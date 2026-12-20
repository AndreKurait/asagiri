use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The Darwin access mode for a Linux one: 1 write-only, 2 read-write, and
/// 0 or the reserved 3 read-only.
spec fn access_mode(lf: u32) -> i32 {
    if lf & 3u32 == 1u32 {
        1i32
    } else if lf & 3u32 == 2u32 {
        2i32
    } else {
        0i32
    }
}

fn linux_to_macos_open_flags(lf: u32) -> (result: i32)
    ensures
        // The access mode is the Linux one, 3 read as read-only.
        result & 3i32 == access_mode(lf),
        // O_CREAT (Linux 0o100, Darwin 0x200).
        (result & 0x200i32 != 0) == (lf & 0o100u32 != 0),
        // O_EXCL (0o200, 0x800).
        (result & 0x800i32 != 0) == (lf & 0o200u32 != 0),
        // O_TRUNC (0o1000, 0x400).
        (result & 0x400i32 != 0) == (lf & 0o1000u32 != 0),
        // O_APPEND (0o2000, 0x8).
        (result & 0x8i32 != 0) == (lf & 0o2000u32 != 0),
        // O_NONBLOCK (0o4000, 0x4).
        (result & 0x4i32 != 0) == (lf & 0o4000u32 != 0),
        // O_DIRECTORY (arm64 0o40000, 0x100000).
        (result & 0x100000i32 != 0) == (lf & 0o40000u32 != 0),
        // O_NOFOLLOW (arm64 0o100000, 0x100).
        (result & 0x100i32 != 0) == (lf & 0o100000u32 != 0),
        // No other Darwin bit is ever set.
        result & 0x100F0Fi32 == result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Nothing set: read-only, no flags.
    let none = linux_to_macos_open_flags(0);
    assert(0u32 & 3u32 == 0u32) by (bit_vector);
    assert(0u32 & 0o100u32 == 0) by (bit_vector);
    assert(0u32 & 0o200u32 == 0) by (bit_vector);
    assert(0u32 & 0o1000u32 == 0) by (bit_vector);
    assert(0u32 & 0o2000u32 == 0) by (bit_vector);
    assert(0u32 & 0o4000u32 == 0) by (bit_vector);
    assert(0u32 & 0o40000u32 == 0) by (bit_vector);
    assert(0u32 & 0o100000u32 == 0) by (bit_vector);
    assert(none & 3i32 == 0i32);
    assert(none == 0i32) by (bit_vector)
        requires
            none & 3i32 == 0i32,
            none & 0x100F0Fi32 == none,
            none & 0x200i32 == 0, none & 0x800i32 == 0, none & 0x400i32 == 0, none & 0x8i32 == 0,
            none & 0x4i32 == 0, none & 0x100000i32 == 0, none & 0x100i32 == 0,
    {
    }

    // O_RDWR | O_CREAT | O_TRUNC | O_NOFOLLOW.
    let rw = linux_to_macos_open_flags(0o101102);
    assert(0o101102u32 & 3u32 == 2u32) by (bit_vector);
    assert(0o101102u32 & 0o100u32 != 0) by (bit_vector);
    assert(0o101102u32 & 0o200u32 == 0) by (bit_vector);
    assert(0o101102u32 & 0o1000u32 != 0) by (bit_vector);
    assert(0o101102u32 & 0o2000u32 == 0) by (bit_vector);
    assert(0o101102u32 & 0o4000u32 == 0) by (bit_vector);
    assert(0o101102u32 & 0o40000u32 == 0) by (bit_vector);
    assert(0o101102u32 & 0o100000u32 != 0) by (bit_vector);
    assert(rw == 0x702i32) by (bit_vector)
        requires
            rw & 3i32 == 2i32,
            rw & 0x100F0Fi32 == rw,
            rw & 0x200i32 != 0, rw & 0x800i32 == 0, rw & 0x400i32 != 0, rw & 0x8i32 == 0,
            rw & 0x4i32 == 0, rw & 0x100000i32 == 0, rw & 0x100i32 != 0,
    {
    }

    // O_WRONLY | O_EXCL | O_APPEND | O_NONBLOCK | O_DIRECTORY | O_SYNC (0o4010000) | O_CLOEXEC (0o2000000).
    let wo = linux_to_macos_open_flags(0o6046201);
    assert(0o6046201u32 & 3u32 == 1u32) by (bit_vector);
    assert(0o6046201u32 & 0o100u32 == 0) by (bit_vector);
    assert(0o6046201u32 & 0o200u32 != 0) by (bit_vector);
    assert(0o6046201u32 & 0o1000u32 == 0) by (bit_vector);
    assert(0o6046201u32 & 0o2000u32 != 0) by (bit_vector);
    assert(0o6046201u32 & 0o4000u32 != 0) by (bit_vector);
    assert(0o6046201u32 & 0o40000u32 != 0) by (bit_vector);
    assert(0o6046201u32 & 0o100000u32 == 0) by (bit_vector);
    assert(wo == 0x10080Di32) by (bit_vector)
        requires
            wo & 3i32 == 1i32,
            wo & 0x100F0Fi32 == wo,
            wo & 0x200i32 == 0, wo & 0x800i32 != 0, wo & 0x400i32 == 0, wo & 0x8i32 != 0,
            wo & 0x4i32 != 0, wo & 0x100000i32 != 0, wo & 0x100i32 == 0,
    {
    }

    // Every bit: the reserved access mode 3 opens read-only, all seven flags kept.
    let all = linux_to_macos_open_flags(u32::MAX);
    assert(0xFFFF_FFFFu32 & 3u32 == 3u32) by (bit_vector);
    assert(0xFFFF_FFFFu32 & 0o100u32 != 0) by (bit_vector);
    assert(0xFFFF_FFFFu32 & 0o200u32 != 0) by (bit_vector);
    assert(0xFFFF_FFFFu32 & 0o1000u32 != 0) by (bit_vector);
    assert(0xFFFF_FFFFu32 & 0o2000u32 != 0) by (bit_vector);
    assert(0xFFFF_FFFFu32 & 0o4000u32 != 0) by (bit_vector);
    assert(0xFFFF_FFFFu32 & 0o40000u32 != 0) by (bit_vector);
    assert(0xFFFF_FFFFu32 & 0o100000u32 != 0) by (bit_vector);
    assert(all == 0x100F0Ci32) by (bit_vector)
        requires
            all & 3i32 == 0i32,
            all & 0x100F0Fi32 == all,
            all & 0x200i32 != 0, all & 0x800i32 != 0, all & 0x400i32 != 0, all & 0x8i32 != 0,
            all & 0x4i32 != 0, all & 0x100000i32 != 0, all & 0x100i32 != 0,
    {
    }
}

}
