use vstd::prelude::*;

verus! {

fn refuse_after_wait(halted_at_claim: bool, halting: bool, vm_gone: bool) -> (result: bool)
    ensures
        vm_gone ==> result,
        !vm_gone && halting && !halted_at_claim ==> result,
        !vm_gone && halted_at_claim ==> !result,
        !vm_gone && !halting ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let began_to_stop = refuse_after_wait(false, true, false);
    assert(began_to_stop);
    let vm_went = refuse_after_wait(false, false, true);
    assert(vm_went);
    let everything = refuse_after_wait(true, true, true);
    assert(everything);
    let nothing = refuse_after_wait(false, false, false);
    assert(!nothing);
    let stopping_at_claim = refuse_after_wait(true, true, false);
    assert(!stopping_at_claim);
    let stopped_since = refuse_after_wait(true, false, false);
    assert(!stopped_since);
}

}
