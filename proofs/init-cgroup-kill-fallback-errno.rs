use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn fallback_errno(errno: Option<i32>) -> (result: bool)
    ensures
        result == (errno == Some(2i32) || errno == Some(95i32)),
        errno is None ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let enoent = fallback_errno(Some(2));
    assert(enoent);
    let eopnotsupp = fallback_errno(Some(95));
    assert(eopnotsupp);
    // EPERM, EIO, EACCES, ENOTDIR, EINVAL, EROFS, the neighbours of 95, a negative value and zero.
    let eperm = fallback_errno(Some(1));
    assert(!eperm);
    let eio = fallback_errno(Some(5));
    assert(!eio);
    let eacces = fallback_errno(Some(13));
    assert(!eacces);
    let enotdir = fallback_errno(Some(20));
    assert(!enotdir);
    let einval = fallback_errno(Some(22));
    assert(!einval);
    let erofs = fallback_errno(Some(30));
    assert(!erofs);
    let below = fallback_errno(Some(94));
    assert(!below);
    let above = fallback_errno(Some(96));
    assert(!above);
    let negative = fallback_errno(Some(-2));
    assert(!negative);
    let zero = fallback_errno(Some(0));
    assert(!zero);
    let none = fallback_errno(None);
    assert(!none);
}

}
