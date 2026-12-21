use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn any(held: Seq<bool>) -> bool {
    exists|i: int| 0 <= i < held.len() && #[trigger] held[i]
}

spec fn all(held: Seq<bool>) -> bool {
    forall|i: int| 0 <= i < held.len() ==> #[trigger] held[i]
}

fn condition_keeps(exclude: bool, arches_empty: bool, arch_matched: bool, held: &[bool], kernel_at_least: Option<bool>) -> (result: bool)
    ensures
        exclude ==> result == (!arch_matched && !any(held@) && kernel_at_least != Some(true)),
        !exclude ==> result == ((arches_empty || arch_matched) && all(held@) && kernel_at_least != Some(false)),
        exclude && kernel_at_least == Some(true) ==> !result,
        !exclude && kernel_at_least == Some(false) ==> !result,
        kernel_at_least is None && arches_empty && held@.len() == 0 && !arch_matched ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none: [bool; 0] = [];
    let one_held = [true];
    let one_missing = [false];
    let mixed = [true, false];
    let both = [true, true];
    // An empty condition keeps the rule either way.
    let r = condition_keeps(false, true, false, &none, None);
    assert(r);
    let r = condition_keeps(true, true, false, &none, None);
    assert(r);
    // includes: every capability, an architecture of this machine or none, a new enough kernel.
    let r = condition_keeps(false, false, true, &one_held, Some(true));
    assert(r);
    let r = condition_keeps(false, true, false, &one_missing, None);
    assert(!r);
    let r = condition_keeps(false, true, false, &mixed, None);
    proof { assert(!mixed@[1]); }
    assert(!r);
    let r = condition_keeps(false, true, false, &both, None);
    assert(r);
    let r = condition_keeps(false, false, false, &none, None);
    assert(!r);
    let r = condition_keeps(false, true, false, &none, Some(false));
    assert(!r);
    // excludes: any capability, this architecture, a new enough kernel drops it.
    let r = condition_keeps(true, true, false, &mixed, None);
    proof { assert(mixed@[0]); }
    assert(!r);
    let r = condition_keeps(true, true, false, &one_missing, None);
    proof { assert(!one_missing@[0]); }
    assert(r);
    let r = condition_keeps(true, false, true, &none, None);
    assert(!r);
    let r = condition_keeps(true, false, false, &none, None);
    assert(r);
    let r = condition_keeps(true, true, false, &none, Some(true));
    assert(!r);
    let r = condition_keeps(true, true, false, &none, Some(false));
    assert(r);
}

}
