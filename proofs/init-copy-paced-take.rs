use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn paced_take(filled: usize, len: usize) -> (result: usize)
    requires
        filled <= PACED_CHUNK,
    ensures
        result == (if len < PACED_CHUNK - filled { len } else { (PACED_CHUNK - filled) as usize }),
        result <= len,
        filled + result <= PACED_CHUNK,
        filled + result <= u32::MAX,
        (len > 0 && filled < PACED_CHUNK) ==> result > 0,
        PACED_CHUNK == 65536,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let first = paced_take(0, 65536 + 1234);
    assert(first == 65536);
    let rest = paced_take(0, 1234);
    assert(rest == 1234);
    let tail = paced_take(65535, 10);
    assert(tail == 1);
    let full = paced_take(65536, 10);
    assert(full == 0);
    let nothing = paced_take(100, 0);
    assert(nothing == 0);
}

}
