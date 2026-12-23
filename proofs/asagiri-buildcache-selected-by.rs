use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn selected_by(in_use: bool, shared: bool, all: bool, inuse: bool, parent: bool, want_shared: bool, want_private: bool, matches: bool) -> (result: bool)
    ensures
        // Never a record a build uses, and never a shared record without `all`.
        in_use ==> !result,
        shared && !all ==> !result,
        // The `inuse` and `parent` filters take nothing.
        inuse ==> !result,
        parent ==> !result,
        // The type, id, description and age filters must all hold.
        !matches ==> !result,
        // `shared` takes only shared records, `private` only the others; both take nothing.
        want_shared && !shared ==> !result,
        want_private && shared ==> !result,
        want_shared && want_private ==> !result,
        // Everything else is taken.
        result == (!in_use && !inuse && !parent && (all || !shared) && (!want_shared || shared)
            && (!want_private || !shared) && matches),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let plain = selected_by(false, false, false, false, false, false, false, true);
    assert(plain);
    let busy = selected_by(true, false, true, false, false, false, false, true);
    assert(!busy);
    let shared_without_all = selected_by(false, true, false, false, false, true, false, true);
    assert(!shared_without_all);
    let shared_with_all = selected_by(false, true, true, false, false, true, false, true);
    assert(shared_with_all);
    let private_only = selected_by(false, true, true, false, false, false, true, true);
    assert(!private_only);
    let private_kept = selected_by(false, false, true, false, false, false, true, true);
    assert(private_kept);
    let inuse_filter = selected_by(false, false, true, true, false, false, false, true);
    assert(!inuse_filter);
    let parent_filter = selected_by(false, false, true, false, true, false, false, true);
    assert(!parent_filter);
    let unmatched = selected_by(false, false, true, false, false, false, false, false);
    assert(!unmatched);
}

}
