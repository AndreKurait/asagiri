use vstd::prelude::*;

verus! {

fn unpack_cap_want(buf_len: usize, left: u64) -> (result: usize)
    ensures
        result as int == if (buf_len as int) < (left as int) { buf_len as int } else { left as int },
        result <= buf_len,
        result as int <= left as int,
        buf_len > 0 && left > 0 ==> result > 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = unpack_cap_want(512, 32768);
    assert(r == 512);
    let r = unpack_cap_want(8192, 100);
    assert(r == 100);
    let r = unpack_cap_want(0, 100);
    assert(r == 0);
    let r = unpack_cap_want(8192, 0);
    assert(r == 0);
    let r = unpack_cap_want(100, 100);
    assert(r == 100);
    let r = unpack_cap_want(usize::MAX, u64::MAX);
    assert(r == usize::MAX);
}

}
