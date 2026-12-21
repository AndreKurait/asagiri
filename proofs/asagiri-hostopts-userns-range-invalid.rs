use vstd::prelude::*;

verus! {

fn userns_range_invalid(c: u32, h: u32, l: u32) -> (result: bool)
    ensures
        result == (l == 0 || c as int + l as int > u32::MAX as int || h as int + l as int > u32::MAX as int),
        l == 0 ==> result,
        c as int + l as int > u32::MAX as int ==> result,
        h as int + l as int > u32::MAX as int ==> result,
        !result ==> l >= 1 && c as int + l as int <= u32::MAX as int && h as int + l as int <= u32::MAX as int,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = userns_range_invalid(0, 100000, 65536);
    assert(!r);
    let r = userns_range_invalid(0, 100000, 0);
    assert(r);
    // A range may end exactly at u32::MAX, never past it.
    let r = userns_range_invalid(4294967294, 0, 1);
    assert(!r);
    let r = userns_range_invalid(4294967294, 0, 2);
    assert(r);
    let r = userns_range_invalid(0, 4294967294, 1);
    assert(!r);
    let r = userns_range_invalid(0, 4294967294, 2);
    assert(r);
    let r = userns_range_invalid(0, 0, 4294967295);
    assert(!r);
    let r = userns_range_invalid(1, 0, 4294967295);
    assert(r);
}

}
