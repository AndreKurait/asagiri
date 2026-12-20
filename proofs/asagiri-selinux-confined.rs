use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn confined(host_confines: bool, disabled: bool, unconfined_by_mode: bool, has_process_override: bool) -> (result: bool)
    ensures
        !host_confines ==> !result,
        disabled ==> !result,
        unconfined_by_mode && !has_process_override ==> !result,
        host_confines && !disabled && !unconfined_by_mode ==> result,
        host_confines && !disabled && has_process_override ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let plain = confined(true, false, false, false);
    assert(plain);
    let no_selinux = confined(false, false, false, true);
    assert(!no_selinux);
    let disabled = confined(true, true, false, true);
    assert(!disabled);
    let privileged = confined(true, false, true, false);
    assert(!privileged);
    let privileged_with_label = confined(true, false, true, true);
    assert(privileged_with_label);
    let label_only = confined(true, false, false, true);
    assert(label_only);
}

}
