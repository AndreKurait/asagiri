use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn is_ctl(b: u8) -> (result: bool)
    ensures
        result == ((b <= 0x1fu8 && b != 0x09u8) || b == 0x7fu8),
        b == 0x09u8 ==> !result,
        (0x20u8 <= b && b <= 0x7eu8) ==> !result,
        b >= 0x80u8 ==> !result,
        (b == 0x00u8 || b == 0x0au8 || b == 0x0du8 || b == 0x1fu8) ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r1 = is_ctl(0x00);
    assert(r1);
    let r2 = is_ctl(b'\r');
    assert(r2);
    let r3 = is_ctl(b'\n');
    assert(r3);
    let r4 = is_ctl(0x1f);
    assert(r4);
    let r5 = is_ctl(b'\t');
    assert(!r5);
    let r6 = is_ctl(b' ');
    assert(!r6);
    let r7 = is_ctl(b'~');
    assert(!r7);
    let r8 = is_ctl(0x7f);
    assert(r8);
    let r9 = is_ctl(0x80);
    assert(!r9);
    let r10 = is_ctl(0xff);
    assert(!r10);
}

}
