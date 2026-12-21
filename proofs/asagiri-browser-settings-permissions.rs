use vstd::prelude::*;

verus! {

fn browser_permissions(enabled: bool, allow_container_changes: bool, password_configured: bool) -> (result: (bool, bool))
    ensures
        result.0 == (enabled && password_configured),
        result.1 == (enabled && allow_container_changes && password_configured),
        !password_configured ==> !result.0 && !result.1,
        !enabled ==> !result.1,
        result.1 ==> result.0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // stored flags without a password hash give nothing
    let r = browser_permissions(true, true, false);
    assert(r.0 == false && r.1 == false);
    // container changes are never allowed while the browser is off
    let r = browser_permissions(false, true, true);
    assert(r.0 == false && r.1 == false);
    let r = browser_permissions(true, false, true);
    assert(r.0 == true && r.1 == false);
    let r = browser_permissions(true, true, true);
    assert(r.0 == true && r.1 == true);
    let r = browser_permissions(false, false, false);
    assert(r.0 == false && r.1 == false);
}

}
