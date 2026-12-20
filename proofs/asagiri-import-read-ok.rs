use vstd::prelude::*;

verus! {

fn read_ok(code: Option<i32>, force: bool, extracted: bool) -> (result: bool)
    ensures
        result == (code == Some(0i32) || (code == Some(1i32) && force && extracted)),
        code == Some(0i32) ==> result,
        !force ==> result == (code == Some(0i32)),
        !extracted ==> result == (code == Some(0i32)),
        result ==> (code == Some(0i32) || code == Some(1i32)),
        code is None ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r0 = read_ok(Some(0i32), false, false);
    assert(r0);
    let r1 = read_ok(Some(0i32), false, true);
    assert(r1);
    let r2 = read_ok(Some(1i32), false, true);
    assert(!r2);
    let r3 = read_ok(Some(1i32), true, true);
    assert(r3);
    let r4 = read_ok(Some(1i32), true, false);
    assert(!r4);
    let r5 = read_ok(Some(2i32), true, true);
    assert(!r5);
    let r6 = read_ok(Some(125i32), true, true);
    assert(!r6);
    let r7 = read_ok(Some(-1i32), true, true);
    assert(!r7);
    let r8 = read_ok(Some(i32::MAX), true, true);
    assert(!r8);
    let r9 = read_ok(None::<i32>, true, true);
    assert(!r9);
}

}
