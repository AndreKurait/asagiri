use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Linux errno values: EINVAL 22, EPERM 1, EROFS 30 (the same on x86_64 and aarch64).
spec fn let_through(errno: Option<i32>) -> bool {
    errno == Some(22i32) || errno == Some(1i32) || errno == Some(30i32)
}

fn chown_errno_refused(errno: Option<i32>) -> (result: bool)
    ensures
        result == let_through(errno),
        errno == None::<i32> ==> !result,
        result ==> errno.is_some(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let eperm = chown_errno_refused(Some(1));
    assert(eperm);
    let einval = chown_errno_refused(Some(22));
    assert(einval);
    let erofs = chown_errno_refused(Some(30));
    assert(erofs);
    let ebadf = chown_errno_refused(Some(9));
    assert(!ebadf);
    let eio = chown_errno_refused(Some(5));
    assert(!eio);
    let zero = chown_errno_refused(Some(0));
    assert(!zero);
    let negative = chown_errno_refused(Some(-22));
    assert(!negative);
    let none = chown_errno_refused(None);
    assert(!none);
}

}
