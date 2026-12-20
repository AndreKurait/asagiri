use vstd::prelude::*;

verus! {

spec fn min3(a: int, b: int, c: int) -> int {
    let ab = if a <= b { a } else { b };
    if ab <= c { ab } else { c }
}

fn one_by_one_end(last: u32, hard: u64, infinity: u64) -> (result: Option<u64>)
    ensures
        (hard == infinity && last == u32::MAX) ==> result == None::<u64>,
        !(hard == infinity && last == u32::MAX) ==> result == Some(min3(hard as int, i32::MAX as int, last as int + 1) as u64),
        match result {
            Some(end) => end <= i32::MAX && end <= hard && end as int <= last as int + 1,
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let unlimited = one_by_one_end(u32::MAX, u64::MAX, u64::MAX);
    assert(unlimited == None::<u64>);
    let bounded_by_keep = one_by_one_end(9, u64::MAX, u64::MAX);
    assert(bounded_by_keep == Some(10u64));
    let to_the_top = one_by_one_end(u32::MAX, 1024, u64::MAX);
    assert(to_the_top == Some(1024u64));
    let huge_limit = one_by_one_end(u32::MAX, 0x1_0000_0000, u64::MAX);
    assert(huge_limit == Some(0x7fff_ffffu64));
    let below_limit = one_by_one_end(99, 1024, u64::MAX);
    assert(below_limit == Some(100u64));
    let zero = one_by_one_end(0, 0, u64::MAX);
    assert(zero == Some(0u64));
}

}
