use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Index `j` holds a largest descriptor of the snapshot.
spec fn is_max(s: Seq<i32>, j: int) -> bool {
    0 <= j < s.len() && forall|k: int| 0 <= k < s.len() ==> #[trigger] s[k] <= s[j]
}

// The sweep bound for a largest descriptor `m`: m + 256, saturating at
// i32::MAX, then kept within 1024..=16384.
spec fn sweep_of(m: int) -> int {
    let t = if m + 256 > i32::MAX as int { i32::MAX as int } else { m + 256 };
    if t < 1024 {
        1024
    } else if t > 16384 {
        16384
    } else {
        t
    }
}

fn sweep_to(open_fds: &[i32]) -> (result: i32)
    ensures
        open_fds@.len() == 0 ==> result == 1024,
        open_fds@.len() > 0 ==> exists|j: int| #[trigger] is_max(open_fds@, j) && result as int == sweep_of(open_fds@[j] as int),
        1024 <= result <= 16384,
        forall|k: int| 0 <= k < open_fds@.len() && open_fds@[k] <= 16128 ==> #[trigger] open_fds@[k] < result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [i32; 0] = [];
    let r = sweep_to(&empty);
    assert(r == 1024);

    let low: [i32; 1] = [3];
    let r = sweep_to(&low);
    proof { assert(is_max(low@, 0)); }
    assert(r == 1024);

    // 768 + 256 is exactly the lower bound.
    let at_floor: [i32; 1] = [768];
    let r = sweep_to(&at_floor);
    assert(r == 1024);

    let mixed: [i32; 3] = [5, 900, 7];
    assert(mixed@[1] == 900);
    let r = sweep_to(&mixed);
    assert(r == 1156);

    // 16128 + 256 is exactly the upper bound.
    let at_ceiling: [i32; 1] = [16128];
    let r = sweep_to(&at_ceiling);
    assert(r == 16384);

    let above: [i32; 2] = [16129, 4];
    assert(above@[0] == 16129);
    let r = sweep_to(&above);
    assert(r == 16384);

    let huge: [i32; 2] = [3, i32::MAX];
    assert(huge@[1] == i32::MAX);
    let r = sweep_to(&huge);
    assert(r == 16384);
}

}
