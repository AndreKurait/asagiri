use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// Byte `i` of `name` is a `:` with no `/` after it: a tag in the last
/// path component.
spec fn tag_colon_at(name: Seq<u8>, i: int) -> bool {
    0 <= i < name.len() && name[i] == 58u8
        && forall|j: int| i < j < name.len() ==> name[j] != 47u8
}

fn needs_latest_tag(name: &[u8]) -> (result: bool)
    ensures
        result == !(exists|i: int| tag_colon_at(name@, i)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "alpine"
    let alpine: [u8; 6] = [97, 108, 112, 105, 110, 101];
    let r = needs_latest_tag(&alpine);
    assert(r);
    // "app:1"
    let app: [u8; 5] = [97, 112, 112, 58, 49];
    let r = needs_latest_tag(&app);
    assert(tag_colon_at(app@, 3));
    assert(!r);
    // "h:5/a": a registry port is not a tag
    let port: [u8; 5] = [104, 58, 53, 47, 97];
    let r = needs_latest_tag(&port);
    assert(r);
    // "h:5/a:1"
    let both: [u8; 7] = [104, 58, 53, 47, 97, 58, 49];
    let r = needs_latest_tag(&both);
    assert(tag_colon_at(both@, 5));
    assert(!r);
    // "", "a/", ":" and "a:/"
    let empty: [u8; 0] = [];
    let r = needs_latest_tag(&empty);
    assert(r);
    let slash: [u8; 2] = [97, 47];
    let r = needs_latest_tag(&slash);
    assert(r);
    let colon: [u8; 1] = [58];
    let r = needs_latest_tag(&colon);
    assert(tag_colon_at(colon@, 0));
    assert(!r);
    let colon_slash: [u8; 3] = [97, 58, 47];
    let r = needs_latest_tag(&colon_slash);
    assert(r);
}

}
