use vstd::prelude::*;

verus! {

/// A label as the prover compares it: its characters, None for no label.
spec fn label(l: Option<&str>) -> Option<Seq<char>> {
    match l {
        Some(s) => Some(s@),
        None => None,
    }
}

fn needs_relabel_of(mounted: bool, live: Option<&str>, requested: Option<&str>) -> (result: bool)
    ensures
        result == (mounted && requested.is_some() && label(live) != label(requested)),
        !mounted ==> !result,
        requested.is_none() ==> !result,
        mounted && requested.is_some() && live.is_none() ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let lbl = "system_u:object_r:container_file_t:s0:c1,c2";
    let other = "system_u:object_r:container_file_t:s0:c3,c4";
    let first = needs_relabel_of(false, None, Some(lbl));
    assert(!first);
    let copy = needs_relabel_of(true, Some(lbl), None);
    assert(!copy);
    let same = needs_relabel_of(true, Some(lbl), Some(lbl));
    assert(!same);
    let unlabeled_copy = needs_relabel_of(true, None, None);
    assert(!unlabeled_copy);
    let then_labeled = needs_relabel_of(true, None, Some(lbl));
    assert(then_labeled);
    let empty_label = needs_relabel_of(true, None, Some(""));
    assert(empty_label);
    let unmounted_other = needs_relabel_of(false, Some(lbl), Some(other));
    assert(!unmounted_other);
}

}
