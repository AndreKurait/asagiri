use vstd::prelude::*;

verus! {

/// `cur` names a context other than empty, `default` and ours: only then
/// is its meta.json looked for (and only when the name is valid).
spec fn named_other(cur: Seq<char>, ours: Seq<char>) -> bool {
    cur.len() > 0 && cur != "default"@ && cur != ours
}

/// `cur` names a context that is gone, `meta` being whether its meta.json is there.
spec fn dangling(cur: Seq<char>, ours: Seq<char>, desktop_installed: bool, name_valid: bool, meta: bool) -> bool {
    named_other(cur, ours) && (!name_valid || !meta || (cur == "desktop-linux"@ && !desktop_installed))
}

/// Whether currentContext is set to ours.
spec fn sets(force_use: bool, set_current_if_empty: bool, cur: Seq<char>, ours: Seq<char>, desktop_installed: bool, name_valid: bool, meta: bool) -> bool {
    (force_use || (set_current_if_empty && (dangling(cur, ours, desktop_installed, name_valid, meta) || (cur.len() == 0 && !desktop_installed))))
        && cur != ours
}

fn sets_current(force_use: bool, set_current_if_empty: bool, cur: &str, ours: &str, desktop_installed: bool, name_valid: bool, meta_exists: impl FnOnce() -> bool) -> (result: bool)
    requires
        // meta.json may be looked for only for a valid name of another context.
        named_other(cur@, ours@) && name_valid ==> meta_exists.requires(()),
    ensures
        // Looked for: the answer decides with the rest.
        named_other(cur@, ours@) && name_valid ==> exists|m: bool| #[trigger] meta_exists.ensures((), m)
            && result == sets(force_use, set_current_if_empty, cur@, ours@, desktop_installed, name_valid, m),
        // Not looked for: the answer cannot matter.
        !(named_other(cur@, ours@) && name_valid) ==> result == sets(force_use, set_current_if_empty, cur@, ours@, desktop_installed, name_valid, true),
        // The repair at every start (neither flag) never changes currentContext.
        !force_use && !set_current_if_empty ==> !result,
        // Never set when it already is ours; --use always sets it otherwise.
        cur@ == ours@ ==> !result,
        force_use && cur@ != ours@ ==> result,
        // `default` is never replaced without --use, nor is an empty one while Docker Desktop is installed.
        !force_use && cur@ == "default"@ ==> !result,
        !force_use && cur@.len() == 0 && desktop_installed ==> !result,
        // An invalid name of another context is replaced by setup.
        set_current_if_empty && named_other(cur@, ours@) && !name_valid ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("default");
        reveal_strlit("desktop-linux");
        reveal_strlit("asagiri");
        reveal_strlit("orbstack");
        reveal_strlit("");
    }
    // Background repair: nothing changes, whatever currentContext is.
    let r = sets_current(false, false, "desktop-linux", "asagiri", false, true, || -> (r: bool) ensures !r { false });
    assert(!r);
    let r = sets_current(false, false, "", "asagiri", false, false, || -> (r: bool) requires false { true });
    assert(!r);
    // Setup: an empty one with no Docker Desktop is set; with Docker Desktop it is left.
    let r = sets_current(false, true, "", "asagiri", false, false, || -> (r: bool) requires false { true });
    assert(r);
    let r = sets_current(false, true, "", "asagiri", true, false, || -> (r: bool) requires false { true });
    assert(!r);
    // Setup: desktop-linux with Docker Desktop removed is dangling; installed and present it stays.
    let r = sets_current(false, true, "desktop-linux", "asagiri", false, true, || -> (r: bool) ensures r { true });
    assert(r);
    let r = sets_current(false, true, "desktop-linux", "asagiri", true, true, || -> (r: bool) ensures r { true });
    assert(!r);
    // Setup: another engine's context whose meta.json is there stays; gone, it is replaced.
    let r = sets_current(false, true, "orbstack", "asagiri", true, true, || -> (r: bool) ensures r { true });
    assert(!r);
    let r = sets_current(false, true, "orbstack", "asagiri", true, true, || -> (r: bool) ensures !r { false });
    assert(r);
    // default is never dangling, and ours is never rewritten.
    let r = sets_current(false, true, "default", "asagiri", false, true, || -> (r: bool) requires false { true });
    assert(!r);
    let r = sets_current(true, true, "asagiri", "asagiri", false, true, || -> (r: bool) requires false { true });
    assert(!r);
    // --use replaces a context that is there.
    let r = sets_current(true, false, "orbstack", "asagiri", true, true, || -> (r: bool) ensures r { true });
    assert(r);
}

}
