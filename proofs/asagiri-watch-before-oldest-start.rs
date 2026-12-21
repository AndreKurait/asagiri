use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `start_of` says source `i` holds the path and was added at event `s`.
spec fn holds<R, F: Fn(&R) -> Option<u64>>(roots: Seq<R>, start_of: F, i: int, s: u64) -> bool {
    0 <= i < roots.len() && start_of.ensures((&roots[i],), Some(s))
}

/// Some source holds the path.
spec fn held<R, F: Fn(&R) -> Option<u64>>(roots: Seq<R>, start_of: F) -> bool {
    exists|i: int, s: u64| #[trigger] holds(roots, start_of, i, s)
}

/// `id` is at or below the start of every source that holds the path.
spec fn before_all<R, F: Fn(&R) -> Option<u64>>(roots: Seq<R>, start_of: F, id: u64) -> bool {
    forall|i: int, s: u64| #[trigger] holds(roots, start_of, i, s) ==> id <= s
}

fn before_oldest_start<R>(id: u64, roots: &[R], start_of: impl Fn(&R) -> Option<u64>) -> (result: bool)
    requires
        forall|i: int| 0 <= i < roots@.len() ==> start_of.requires((&roots@[i],)),
        forall|i: int, a: Option<u64>, b: Option<u64>|
            0 <= i < roots@.len() && start_of.ensures((&roots@[i],), a) && start_of.ensures((&roots@[i],), b) ==> a == b,
    ensures
        result == (held(roots@, start_of) && before_all(roots@, start_of, id)),
        !held(roots@, start_of) ==> !result,
        roots@.len() == 0 ==> !result,
        result ==> forall|i: int, s: u64| #[trigger] holds(roots@, start_of, i, s) ==> id <= s,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let starts: [u64; 3] = [100, 5, 7];
    let covered: [bool; 3] = [true, true, false];
    let idx: [usize; 3] = [0, 1, 2];
    let start_of = |i: &usize| -> (r: Option<u64>)
        requires *i < 3,
        ensures r == (if covered@[*i as int] { Some(starts@[*i as int]) } else { None::<u64> }),
    {
        if covered[*i] { Some(starts[*i]) } else { None }
    };
    let a = start_of(&idx[0]);
    let b = start_of(&idx[1]);
    let c = start_of(&idx[2]);
    assert(holds(idx@, start_of, 0, 100u64));
    assert(holds(idx@, start_of, 1, 5u64));
    let r = before_oldest_start(5, &idx, start_of);
    assert(r);
    let r = before_oldest_start(6, &idx, start_of);
    assert(!r);
    let r = before_oldest_start(0, &idx, start_of);
    assert(r);
    let none: [usize; 0] = [];
    let r = before_oldest_start(0, &none, start_of);
    assert(!r);
    let only_last: [usize; 1] = [2];
    let q = start_of(&only_last[0]);
    let r = before_oldest_start(0, &only_last, start_of);
    assert(!r);
    let parent: [usize; 1] = [0];
    let p = start_of(&parent[0]);
    assert(holds(parent@, start_of, 0, 100u64));
    let r = before_oldest_start(100, &parent, start_of);
    assert(r);
    let r = before_oldest_start(101, &parent, start_of);
    assert(!r);
    let r = before_oldest_start(u64::MAX, &parent, start_of);
    assert(!r);
}

}
