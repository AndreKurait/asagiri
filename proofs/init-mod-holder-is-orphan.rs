use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn holder_is_orphan(old: i32, own: u32, parent_is_daemon: bool) -> (result: bool)
    ensures
        // Never a process group, every process (kill(-1)), PID 0 or PID 1.
        result ==> old >= 2,
        // Never this process.
        result ==> old as int != own as int,
        // Never an agent whose daemon is alive.
        result ==> !parent_is_daemon,
        // Every other recorded agent is stopped, as before.
        (old >= 2 && old as int != own as int && !parent_is_daemon) ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let init = holder_is_orphan(1, 500, false);
    assert(!init);
    let none = holder_is_orphan(0, 500, false);
    assert(!none);
    let group = holder_is_orphan(-1, 500, false);
    assert(!group);
    let me = holder_is_orphan(500, 500, false);
    assert(!me);
    let alive = holder_is_orphan(2, 500, true);
    assert(!alive);
    let orphan = holder_is_orphan(2, 500, false);
    assert(orphan);
    let high = holder_is_orphan(i32::MAX, u32::MAX, false);
    assert(high);
    // A u32 above i32::MAX never equals an i32 by wrapping.
    let wrapped = holder_is_orphan(2, 0x8000_0002u32, false);
    assert(wrapped);
}

}
