use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn budget_left(remaining: usize, fixed: usize, len: usize) -> (result: Option<usize>)
    ensures
        // It fits exactly when the item's whole size, counted without overflow, is at most the budget.
        fixed + len <= remaining ==> result == Some((remaining - fixed - len) as usize),
        fixed + len > remaining ==> result == None::<usize>,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let exact = budget_left(40, 36, 4);
    assert(exact == Some(0usize));
    let over = budget_left(40, 36, 5);
    assert(over == None::<usize>);
    let line = budget_left(100, 4, 10);
    assert(line == Some(86usize));
    let no_fixed = budget_left(3, 4, 0);
    assert(no_fixed == None::<usize>);
    // fixed + len would wrap to 3 in usize: still refused.
    let wraps = budget_left(10, 4, usize::MAX);
    assert(wraps == None::<usize>);
    let all = budget_left(usize::MAX, 0, usize::MAX);
    assert(all == Some(0usize));
}

}
