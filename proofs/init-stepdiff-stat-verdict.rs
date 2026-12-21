use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn stat_verdict(below: (u64, i64, i64), upper: (u64, i64, i64), is_dir: bool, is_link: bool, is_reg: bool, metadata_only: bool) -> (result: Verdict)
    ensures
        // A directory's size and mtime never decide.
        is_dir ==> result == Verdict::Same,
        !is_dir && (below.0 != upper.0 || below.1 != upper.1) ==> result == Verdict::Changed,
        !is_dir && below.0 == upper.0 && below.1 == upper.1 && (below.2 != 0 || upper.2 != 0)
            ==> result == (if below.2 == upper.2 { Verdict::Same } else { Verdict::Changed }),
        !is_dir && below.0 == upper.0 && below.1 == upper.1 && below.2 == 0 && upper.2 == 0 && is_link
            ==> result == Verdict::CompareLink,
        !is_dir && below.0 == upper.0 && below.1 == upper.1 && below.2 == 0 && upper.2 == 0 && !is_link
            && (upper.0 == 0 || !is_reg) ==> result == Verdict::Same,
        !is_dir && below.0 == upper.0 && below.1 == upper.1 && below.2 == 0 && upper.2 == 0 && !is_link
            && upper.0 != 0 && is_reg ==> result == (if metadata_only { Verdict::Changed } else { Verdict::CompareContent }),
        // Nothing but equal stat fields of a non-directory is ever the same or compared further.
        result != Verdict::Changed && !is_dir ==> below.0 == upper.0 && below.1 == upper.1 && below.2 == upper.2,
        result == Verdict::CompareContent ==> !metadata_only && is_reg && !is_link && upper.0 != 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = stat_verdict((1, 5, 0), (2, 6, 7), true, false, false, true);
    assert(r == Verdict::Same);
    let r = stat_verdict((1, 5, 0), (2, 5, 0), false, false, true, false);
    assert(r == Verdict::Changed);
    let r = stat_verdict((1, 5, 0), (1, 6, 0), false, false, true, false);
    assert(r == Verdict::Changed);
    let r = stat_verdict((1, 5, 3), (1, 5, 3), false, false, true, false);
    assert(r == Verdict::Same);
    let r = stat_verdict((1, 5, 0), (1, 5, 3), false, true, false, false);
    assert(r == Verdict::Changed);
    let r = stat_verdict((1, 5, 3), (1, 5, 0), false, false, true, false);
    assert(r == Verdict::Changed);
    let r = stat_verdict((7, 5, 0), (7, 5, 0), false, true, false, false);
    assert(r == Verdict::CompareLink);
    let r = stat_verdict((0, 5, 0), (0, 5, 0), false, false, true, false);
    assert(r == Verdict::Same);
    let r = stat_verdict((7, 5, 0), (7, 5, 0), false, false, false, false);
    assert(r == Verdict::Same);
    let r = stat_verdict((7, 5, 0), (7, 5, 0), false, false, true, true);
    assert(r == Verdict::Changed);
    let r = stat_verdict((u64::MAX, i64::MIN, 0), (u64::MAX, i64::MIN, 0), false, false, true, false);
    assert(r == Verdict::CompareContent);
}

}
