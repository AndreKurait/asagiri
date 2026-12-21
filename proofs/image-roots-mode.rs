use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The one value that selects the bundled roots only.
spec fn selects_bundled_only(value: Option<&str>) -> bool {
    match value {
        Some(v) => v@ == "webpki"@,
        None => false,
    }
}

fn mode_of(value: Option<&str>) -> (result: Mode)
    ensures
        selects_bundled_only(value) ==> result == Mode::BundledOnly,
        !selects_bundled_only(value) ==> result == Mode::Merged,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("webpki");
        reveal_strlit("");
        reveal_strlit("WEBPKI");
        reveal_strlit("webpki ");
        reveal_strlit("system");
    }
    let chosen = mode_of(Some("webpki"));
    assert(chosen == Mode::BundledOnly);
    let unset = mode_of(None);
    assert(unset == Mode::Merged);
    let empty = mode_of(Some(""));
    assert(empty == Mode::Merged);
    let upper = mode_of(Some("WEBPKI"));
    assert(upper == Mode::Merged);
    let spaced = mode_of(Some("webpki "));
    assert(spaced == Mode::Merged);
    let other = mode_of(Some("system"));
    assert(other == Mode::Merged);
}

}
