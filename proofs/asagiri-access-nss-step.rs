use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn nss_step(ret: i32, out_is_null: bool, size: usize, missing_is_absent: bool) -> (result: NssStep)
    ensures
        ret == 0 && out_is_null ==> result == NssStep::Absent,
        ret == 0 && !out_is_null ==> result == NssStep::Found,
        ret == ERANGE && size < MAX_GROW_FROM ==> result == NssStep::Grow((size * 2) as usize),
        ret == ERANGE && size >= MAX_GROW_FROM ==> result == NssStep::Fail(ERANGE),
        ret != 0 && ret != ERANGE && !(missing_is_absent && (ret == ENOENT || ret == ESRCH)) ==> result == NssStep::Fail(ret),
        ret != 0 && ret != ERANGE && missing_is_absent && (ret == ENOENT || ret == ESRCH) ==> result == NssStep::Absent,
        !missing_is_absent && ret != 0 ==> result != NssStep::Absent,
        result == NssStep::Found ==> ret == 0,
        match result { NssStep::Grow(next) => next == size * 2 && next <= 2 * MAX_GROW_FROM, NssStep::Fail(code) => code == ret && code != 0, _ => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = nss_step(0, true, 1024, false);
    assert(r == NssStep::Absent);
    let r = nss_step(0, false, 1024, false);
    assert(r == NssStep::Found);
    let r = nss_step(34, false, 1024, false);
    assert(r == NssStep::Grow(2048));
    let r = nss_step(34, false, 0x0fff_ffff, false);
    assert(r == NssStep::Grow(536870910));
    let r = nss_step(34, false, 0x1000_0000, false);
    assert(r == NssStep::Fail(34));
    let r = nss_step(34, false, usize::MAX, true);
    assert(r == NssStep::Fail(34));
    let r = nss_step(2, true, 1024, false);
    assert(r == NssStep::Fail(2));
    let r = nss_step(3, true, 1024, false);
    assert(r == NssStep::Fail(3));
    let r = nss_step(5, true, 1024, false);
    assert(r == NssStep::Fail(5));
    let r = nss_step(11, false, 1024, true);
    assert(r == NssStep::Fail(11));
    let r = nss_step(2, false, 1024, true);
    assert(r == NssStep::Absent);
    let r = nss_step(3, false, 1024, true);
    assert(r == NssStep::Absent);
    let r = nss_step(-1, false, 1024, true);
    assert(r == NssStep::Fail(-1i32));
}

}
