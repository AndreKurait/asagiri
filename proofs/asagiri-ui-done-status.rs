use vstd::prelude::*;

verus! {

fn done_status(is_stop: bool, status: u16) -> (result: bool)
    ensures
        200 <= status <= 299 ==> result,
        status == 304 ==> result,
        status == 404 ==> result == is_stop,
        !(200 <= status <= 299) && status != 304 && status != 404 ==> !result,
        result == ((200 <= status <= 299) || status == 304 || (is_stop && status == 404)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r1 = done_status(false, 200);
    assert(r1);
    let r2 = done_status(false, 204);
    assert(r2);
    let r3 = done_status(true, 299);
    assert(r3);
    let r4 = done_status(true, 300);
    assert(!r4);
    let r5 = done_status(false, 199);
    assert(!r5);
    let r6 = done_status(false, 100);
    assert(!r6);
    let r7 = done_status(false, 304);
    assert(r7);
    let r8 = done_status(true, 304);
    assert(r8);
    let r9 = done_status(true, 303);
    assert(!r9);
    let r10 = done_status(false, 305);
    assert(!r10);
    let r11 = done_status(true, 404);
    assert(r11);
    let r12 = done_status(false, 404);
    assert(!r12);
    let r13 = done_status(true, 403);
    assert(!r13);
    let r14 = done_status(true, 405);
    assert(!r14);
    let r15 = done_status(true, 409);
    assert(!r15);
    let r16 = done_status(false, 409);
    assert(!r16);
    let r17 = done_status(true, 500);
    assert(!r17);
    let r18 = done_status(false, 0);
    assert(!r18);
    let r19 = done_status(true, 65535);
    assert(!r19);
}

}
