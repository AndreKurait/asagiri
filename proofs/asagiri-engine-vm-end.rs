use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn vm_end(sleeping: bool, shutting_down: bool) -> (result: VmEnd)
    ensures
        sleeping ==> result == VmEnd::Slept,
        !sleeping && shutting_down ==> result == VmEnd::ShutDown,
        !sleeping && !shutting_down ==> result == VmEnd::Crashed,
        (result == VmEnd::Crashed) <==> (!sleeping && !shutting_down),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let shut = vm_end(false, true);
    assert(shut == VmEnd::ShutDown);
    let slept = vm_end(true, false);
    assert(slept == VmEnd::Slept);
    let slept_while_shutting = vm_end(true, true);
    assert(slept_while_shutting == VmEnd::Slept);
    let crashed = vm_end(false, false);
    assert(crashed == VmEnd::Crashed);
}

}
