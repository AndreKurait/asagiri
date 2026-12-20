use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Linux errno values: ENOSYS 38, EPERM 1, EACCES 13, EOPNOTSUPP 95,
// ENOTDIR 20, EISDIR 21 (the same on x86_64 and aarch64).
spec fn expected_fallback(errno: i32) -> bool {
    errno == 38 || errno == 1 || errno == 13 || errno == 95 || errno == 20 || errno == 21
}

fn mount_descriptor_fallback_expected(errno: i32) -> (result: bool)
    ensures
        result == expected_fallback(errno),
        errno <= 0 ==> !result,
        errno > 95 ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let enosys = mount_descriptor_fallback_expected(38);
    assert(enosys);
    let eperm = mount_descriptor_fallback_expected(1);
    assert(eperm);
    let eacces = mount_descriptor_fallback_expected(13);
    assert(eacces);
    let eopnotsupp = mount_descriptor_fallback_expected(95);
    assert(eopnotsupp);
    let enotdir = mount_descriptor_fallback_expected(20);
    assert(enotdir);
    let eisdir = mount_descriptor_fallback_expected(21);
    assert(eisdir);
    let zero = mount_descriptor_fallback_expected(0);
    assert(!zero);
    let negative = mount_descriptor_fallback_expected(-1);
    assert(!negative);
    let einval = mount_descriptor_fallback_expected(22);
    assert(!einval);
    let ebusy = mount_descriptor_fallback_expected(16);
    assert(!ebusy);
    let exdev = mount_descriptor_fallback_expected(18);
    assert(!exdev);
    let enoent = mount_descriptor_fallback_expected(2);
    assert(!enoent);
    let enomem = mount_descriptor_fallback_expected(12);
    assert(!enomem);
    let max = mount_descriptor_fallback_expected(i32::MAX);
    assert(!max);
    let min = mount_descriptor_fallback_expected(i32::MIN);
    assert(!min);
}

}
