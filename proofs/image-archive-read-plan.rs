use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn read_plan(buf_len: usize, read: u64, limit: u64) -> (result: ReadPlan)
    ensures
        buf_len == 0 ==> result == ReadPlan::Nothing,
        buf_len > 0 && read >= limit ==> result == ReadPlan::Probe,
        buf_len > 0 && read < limit && buf_len <= limit - read ==> result == ReadPlan::Take(buf_len),
        buf_len > 0 && read < limit && buf_len > limit - read ==> result == ReadPlan::Take((limit - read) as usize),
        result matches ReadPlan::Take(cap) ==> 1 <= cap <= buf_len && read + cap <= limit,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty = read_plan(0, 0, 1024);
    assert(empty == ReadPlan::Nothing);
    let empty_at_limit = read_plan(0, 1024, 1024);
    assert(empty_at_limit == ReadPlan::Nothing);
    let whole = read_plan(1024, 0, 1024);
    assert(whole == ReadPlan::Take(1024));
    let capped = read_plan(8192, 1000, 1024);
    assert(capped == ReadPlan::Take(24));
    let last_byte = read_plan(1, 1023, 1024);
    assert(last_byte == ReadPlan::Take(1));
    let at_limit = read_plan(1, 1024, 1024);
    assert(at_limit == ReadPlan::Probe);
    let past_limit = read_plan(4096, 2000, 1024);
    assert(past_limit == ReadPlan::Probe);
    let zero_limit = read_plan(16, 0, 0);
    assert(zero_limit == ReadPlan::Probe);
    let huge = read_plan(usize::MAX, 0, u64::MAX);
    assert(huge == ReadPlan::Take(usize::MAX));
}

}
