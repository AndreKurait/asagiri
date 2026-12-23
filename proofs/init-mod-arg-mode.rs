use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The first argument is present and is exactly `w`.
spec fn first_is(first: Option<&[u8]>, w: Seq<u8>) -> bool {
    match first {
        Some(word) => word@ =~= w,
        None => false,
    }
}

spec fn known_first(first: Option<&[u8]>) -> bool {
    first_is(first, b"--node"@) || first_is(first, b"--scope-helper"@) || first_is(first, b"--keeper"@)
}

// The modes asagiri-init runs in; every other outcome is an error.
spec fn accepted(mode: ArgMode) -> bool {
    mode == ArgMode::Default || mode == ArgMode::Node || mode == ArgMode::ScopeHelper || mode == ArgMode::Keeper
}

fn arg_mode(first: Option<&[u8]>, has_second: bool, has_third: bool, valid_pod_id: bool) -> (result: ArgMode)
    ensures
        first.is_none() ==> result == ArgMode::Default,
        first_is(first, b"--node"@) ==> result == (if has_second { ArgMode::ExtraSecond } else { ArgMode::Node }),
        first_is(first, b"--scope-helper"@) ==> result == (if has_second { ArgMode::ExtraSecond } else { ArgMode::ScopeHelper }),
        first_is(first, b"--keeper"@) ==> result == (if !has_second {
            ArgMode::MissingPodId
        } else if has_third {
            ArgMode::ExtraThird
        } else if valid_pod_id {
            ArgMode::Keeper
        } else {
            ArgMode::BadPodId
        }),
        first.is_some() && !known_first(first) ==> result == ArgMode::UnknownFirst,
        accepted(result) <==> (first.is_none()
            || (first_is(first, b"--node"@) && !has_second)
            || (first_is(first, b"--scope-helper"@) && !has_second)
            || (first_is(first, b"--keeper"@) && has_second && !has_third && valid_pod_id)),
        result == ArgMode::Keeper ==> valid_pod_id && has_second && !has_third,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none = arg_mode(None, false, false, false);
    assert(none == ArgMode::Default);
    let node: &[u8] = b"--node";
    let r = arg_mode(Some(node), false, false, false);
    assert(r == ArgMode::Node);
    let r = arg_mode(Some(node), true, false, true);
    assert(r == ArgMode::ExtraSecond);
    let scope: &[u8] = b"--scope-helper";
    let r = arg_mode(Some(scope), false, false, false);
    assert(r == ArgMode::ScopeHelper);
    let r = arg_mode(Some(scope), true, true, true);
    assert(r == ArgMode::ExtraSecond);
    let keeper: &[u8] = b"--keeper";
    let r = arg_mode(Some(keeper), true, false, true);
    assert(r == ArgMode::Keeper);
    let r = arg_mode(Some(keeper), false, false, false);
    assert(r == ArgMode::MissingPodId);
    let r = arg_mode(Some(keeper), true, false, false);
    assert(r == ArgMode::BadPodId);
    let r = arg_mode(Some(keeper), true, true, true);
    assert(r == ArgMode::ExtraThird);
    // Near misses of the three words, and an empty argument.
    let nodes: &[u8] = b"--nodes";
    let r = arg_mode(Some(nodes), false, false, false);
    assert(!(nodes@ =~= b"--node"@)) by { assert(nodes@.len() != b"--node"@.len()); }
    assert(r == ArgMode::UnknownFirst);
    let bare: &[u8] = b"node";
    let r = arg_mode(Some(bare), false, false, false);
    assert(!(bare@ =~= b"--node"@)) by { assert(bare@.len() != b"--node"@.len()); }
    assert(r == ArgMode::UnknownFirst);
    let empty: &[u8] = b"";
    let r = arg_mode(Some(empty), false, false, false);
    assert(r == ArgMode::UnknownFirst);
}

}
