use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn entry_admission(declared: u64, total: u64, limit: u64) -> (result: Admission)
    ensures
        declared > limit ==> result == Admission::EntryTooBig,
        declared <= limit && total + declared > limit ==> result == Admission::TotalTooBig,
        declared <= limit && total + declared <= limit ==> result == Admission::Admitted((total + declared) as u64),
        result matches Admission::Admitted(sum) ==> sum <= limit && sum as int == total + declared,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // One entry exactly at the limit is stored; one byte more is refused.
    let at_limit = entry_admission(1024, 0, 1024);
    assert(at_limit == Admission::Admitted(1024));
    let over = entry_admission(1025, 0, 1024);
    assert(over == Admission::EntryTooBig);
    // Entries that fit alone but not together.
    let fits = entry_admission(20, 40, 64);
    assert(fits == Admission::Admitted(60));
    let cumulative = entry_admission(20, 60, 64);
    assert(cumulative == Admission::TotalTooBig);
    let exact_total = entry_admission(4, 60, 64);
    assert(exact_total == Admission::Admitted(64));
    // Sums past u64::MAX are refused, never wrapped.
    let wraps = entry_admission(2, u64::MAX - 1, u64::MAX);
    assert(wraps == Admission::TotalTooBig);
    let largest = entry_admission(1, u64::MAX - 1, u64::MAX);
    assert(largest == Admission::Admitted(u64::MAX));
    let empty = entry_admission(0, 0, 0);
    assert(empty == Admission::Admitted(0));
}

}
