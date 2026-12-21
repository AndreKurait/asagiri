use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// Two mount IDs conflict only when both are known and differ.
pub open spec fn ids_conflict(x: Option<u64>, y: Option<u64>) -> bool {
    match (x, y) {
        (Some(i), Some(j)) => i != j,
        _ => false,
    }
}

fn same_mount(a: (u64, Option<u64>), b: (u64, Option<u64>)) -> (result: bool)
    ensures
        result == (a.0 == b.0 && !ids_conflict(a.1, b.1)),
        result == (b.0 == a.0 && !ids_conflict(b.1, a.1)),
        a.0 != b.0 ==> !result,
        a.0 == b.0 && (a.1 is None || b.1 is None) ==> result,
        a.0 == b.0 && a.1 == b.1 ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r1 = same_mount((5, Some(1)), (5, Some(1)));
    assert(r1);
    let r2 = same_mount((5, Some(1)), (5, Some(2)));
    assert(!r2);
    let r3 = same_mount((5, None), (5, Some(2)));
    assert(r3);
    let r4 = same_mount((5, Some(2)), (5, None));
    assert(r4);
    let r5 = same_mount((5, None), (5, None));
    assert(r5);
    let r6 = same_mount((5, None), (6, None));
    assert(!r6);
    let r7 = same_mount((5, Some(1)), (6, Some(1)));
    assert(!r7);
    let r8 = same_mount((u64::MAX, Some(0)), (0, Some(0)));
    assert(!r8);
}

}
