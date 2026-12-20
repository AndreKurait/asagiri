use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn permission_gate(enabled: bool, allow_container_changes: bool, is_change: bool) -> (result: Result<(), Denied>)
    ensures
        !enabled ==> result == Err::<(), Denied>(Denied::Disabled),
        enabled && is_change && !allow_container_changes ==> result == Err::<(), Denied>(Denied::ChangesDisabled),
        enabled && !is_change ==> result == Ok::<(), Denied>(()),
        enabled && allow_container_changes ==> result == Ok::<(), Denied>(()),
        result is Ok <==> (enabled && (!is_change || allow_container_changes)),
        is_change && result is Ok ==> enabled && allow_container_changes,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = permission_gate(false, false, false);
    assert(r == Err::<(), Denied>(Denied::Disabled));
    let r = permission_gate(false, true, true);
    assert(r == Err::<(), Denied>(Denied::Disabled));
    let r = permission_gate(false, false, true);
    assert(r == Err::<(), Denied>(Denied::Disabled));
    let r = permission_gate(false, true, false);
    assert(r == Err::<(), Denied>(Denied::Disabled));
    let r = permission_gate(true, false, true);
    assert(r == Err::<(), Denied>(Denied::ChangesDisabled));
    let r = permission_gate(true, false, false);
    assert(r == Ok::<(), Denied>(()));
    let r = permission_gate(true, true, true);
    assert(r == Ok::<(), Denied>(()));
    let r = permission_gate(true, true, false);
    assert(r == Ok::<(), Denied>(()));
}

}
