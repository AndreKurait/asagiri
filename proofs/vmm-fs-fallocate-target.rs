use vstd::prelude::*;

verus! {

fn fallocate_target(offset: u64, length: u64) -> (result: Option<i64>)
    ensures
        offset + length <= i64::MAX ==> result == Some((offset + length) as i64),
        offset + length > i64::MAX ==> result == None::<i64>,
        match result { Some(size) => size >= 0, None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty = fallocate_target(0, 0);
    assert(empty == Some(0i64));
    let small = fallocate_target(4096, 8192);
    assert(small == Some(12288i64));
    let largest = fallocate_target(0x7FFF_FFFF_FFFF_FFFE, 1);
    assert(largest == Some(i64::MAX));
    let one_past = fallocate_target(0, 0x8000_0000_0000_0000);
    assert(one_past == None::<i64>);
    let wraps = fallocate_target(u64::MAX, 2);
    assert(wraps == None::<i64>);
}

}
