use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The Linux errno for each Darwin errno. Darwin and Linux number 1..=34 the
// same except 11 (Darwin EDEADLK, Linux EAGAIN); the other entries are the
// Darwin numbers above 34 that have a Linux meaning the guest relies on.
// Everything else, including 0 and negative values, becomes EIO.
spec fn linux_errno(e: int) -> int {
    if e == 35 { 11 }            // EAGAIN
    else if e == 11 { 35 }       // EDEADLK
    else if e == 63 { 36 }       // ENAMETOOLONG
    else if e == 66 { 39 }       // ENOTEMPTY
    else if e == 78 { 38 }       // ENOSYS
    else if e == 45 || e == 102 { 95 }  // ENOTSUP, EOPNOTSUPP
    else if e == 62 { 40 }       // ELOOP
    else if e == 69 { 122 }      // EDQUOT
    else if e == 93 { 61 }       // ENOATTR -> ENODATA
    else if e == 92 { 84 }       // EILSEQ
    else if 1 <= e <= 34 { e }
    else { 5 }                   // EIO
}

fn macos_to_linux_errno(e: i32) -> (result: i32)
    ensures
        result == linux_errno(e as int),
        1 <= result <= 122,
        1 <= e <= 34 && e != 11 ==> result == e,
        e <= 0 ==> result == 5,
        result == 11 <==> e == 35,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r0 = macos_to_linux_errno(35i32);
    assert(r0 == 11);
    let r1 = macos_to_linux_errno(11i32);
    assert(r1 == 35);
    let r2 = macos_to_linux_errno(63i32);
    assert(r2 == 36);
    let r3 = macos_to_linux_errno(66i32);
    assert(r3 == 39);
    let r4 = macos_to_linux_errno(78i32);
    assert(r4 == 38);
    let r5 = macos_to_linux_errno(45i32);
    assert(r5 == 95);
    let r6 = macos_to_linux_errno(102i32);
    assert(r6 == 95);
    let r7 = macos_to_linux_errno(62i32);
    assert(r7 == 40);
    let r8 = macos_to_linux_errno(69i32);
    assert(r8 == 122);
    let r9 = macos_to_linux_errno(93i32);
    assert(r9 == 61);
    let r10 = macos_to_linux_errno(92i32);
    assert(r10 == 84);
    let r11 = macos_to_linux_errno(1i32);
    assert(r11 == 1);
    let r12 = macos_to_linux_errno(10i32);
    assert(r12 == 10);
    let r13 = macos_to_linux_errno(12i32);
    assert(r13 == 12);
    let r14 = macos_to_linux_errno(34i32);
    assert(r14 == 34);
    let r15 = macos_to_linux_errno(36i32);
    assert(r15 == 5);
    let r16 = macos_to_linux_errno(0i32);
    assert(r16 == 5);
    let r17 = macos_to_linux_errno(-1i32);
    assert(r17 == 5);
    let r18 = macos_to_linux_errno(i32::MIN);
    assert(r18 == 5);
    let r19 = macos_to_linux_errno(i32::MAX);
    assert(r19 == 5);
}

}
