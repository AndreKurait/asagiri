use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn userns_entry_ok(cid: u32, hid: u32, len: u32, existing: usize) -> (result: bool)
    ensures
        result == (len > 0 && cid as int + len as int <= u32::MAX as int && hid as int + len as int <= u32::MAX as int
            && existing < 340),
        result ==> len >= 1,
        result ==> cid as int + len as int <= u32::MAX as int,
        result ==> hid as int + len as int <= u32::MAX as int,
        existing >= 340 ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = userns_entry_ok(0, 65536, 65536, 0);
    assert(r);
    let r = userns_entry_ok(0, 65536, 0, 0);
    assert(!r);
    // Ranges may end exactly at u32::MAX, never past it.
    let r = userns_entry_ok(0, 4294967294, 1, 0);
    assert(r);
    let r = userns_entry_ok(0, 4294967294, 2, 0);
    assert(!r);
    let r = userns_entry_ok(4294967294, 0, 2, 0);
    assert(!r);
    let r = userns_entry_ok(1, 1, 4294967294, 0);
    assert(r);
    // 340 lines at most.
    let r = userns_entry_ok(0, 65536, 1, 339);
    assert(r);
    let r = userns_entry_ok(0, 65536, 1, 340);
    assert(!r);
    let r = userns_entry_ok(0, 65536, 1, usize::MAX);
    assert(!r);
}

}
