use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// What the guest's rlimit takes for one ulimit value: RLIM_INFINITY for
/// any negative value, the value itself otherwise.
spec fn limit(v: i64) -> int {
    if v < 0 { u64::MAX as int } else { v as int }
}

fn rlimit_pair(soft: i64, hard: i64) -> (result: Option<(u64, u64)>)
    ensures
        result is Some <==> limit(soft) <= limit(hard),
        result matches Some(pair) ==> pair.0 as int == limit(soft),
        result matches Some(pair) ==> pair.1 as int == limit(hard),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let both = rlimit_pair(-1, -1);
    assert(both == Some((u64::MAX, u64::MAX)));
    let soft_unlimited = rlimit_pair(-1, 5);
    assert(soft_unlimited is None);
    let hard_unlimited = rlimit_pair(5, -1);
    assert(hard_unlimited == Some((5u64, u64::MAX)));
    let other_negative = rlimit_pair(-7, i64::MIN);
    assert(other_negative == Some((u64::MAX, u64::MAX)));
    let equal = rlimit_pair(5, 5);
    assert(equal == Some((5u64, 5u64)));
    let above = rlimit_pair(6, 5);
    assert(above is None);
    let zero = rlimit_pair(0, 0);
    assert(zero == Some((0u64, 0u64)));
    let widest = rlimit_pair(i64::MAX, i64::MAX);
    assert(widest == Some((i64::MAX as u64, i64::MAX as u64)));
    let finite_below_unlimited = rlimit_pair(i64::MAX, -1);
    assert(finite_below_unlimited == Some((i64::MAX as u64, u64::MAX)));
}

}
