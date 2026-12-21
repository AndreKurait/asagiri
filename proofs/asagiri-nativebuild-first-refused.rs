use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The two entitlements BuildKit knows.
spec fn known(e: Seq<char>) -> bool {
    e == "network.host"@ || e == "security.insecure"@
}

// Whether `allowed` lists `e`.
spec fn listed(e: Seq<char>, allowed: Seq<String>) -> bool {
    exists|j: int| 0 <= j < allowed.len() && (#[trigger] allowed[j])@ == e
}

// An entitlement `granted` hands out: known and listed.
spec fn grantable(e: Seq<char>, allowed: Seq<String>) -> bool {
    known(e) && listed(e, allowed)
}

fn first_refused(asked: &[String], allowed: &[String]) -> (result: Option<(usize, bool)>)
    ensures
        // None exactly when every asked entitlement is known and listed.
        result is None == (forall|i: int| 0 <= i < asked@.len() ==> grantable((#[trigger] asked@[i])@, allowed@)),
        // Some names an asked entitlement, and every one before it is granted.
        result matches Some((i, _)) ==> i < asked@.len()
            && forall|k: int| 0 <= k < i ==> grantable((#[trigger] asked@[k])@, allowed@),
        // It is refused as unknown exactly when BuildKit does not know it, even when listed.
        result matches Some((i, invalid)) ==> invalid == !known(asked@[i as int]@),
        // A known one is refused only when `allowed` does not list it.
        result matches Some((i, invalid)) ==> !invalid ==> !listed(asked@[i as int]@, allowed@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let host = "network.host".to_string();
    let insecure = "security.insecure".to_string();
    let other = "device".to_string();
    let none: Vec<String> = Vec::new();
    let only_host = vec![host.clone()];
    let both = vec![host.clone(), insecure.clone()];
    let ask_host = vec![host.clone()];
    let ask_insecure = vec![insecure.clone()];
    let ask_other_listed = vec![other.clone()];
    let allow_other = vec![other.clone(), host.clone()];
    let ask_two = vec![host.clone(), insecure.clone()];

    let r = first_refused(none.as_slice(), both.as_slice());
    assert(r is None);
    let r = first_refused(ask_host.as_slice(), only_host.as_slice());
    assert(r is None);
    let r = first_refused(ask_insecure.as_slice(), only_host.as_slice());
    assert(r == Some((0usize, false)));
    let r = first_refused(ask_other_listed.as_slice(), allow_other.as_slice());
    assert(r == Some((0usize, true)));
    let r = first_refused(ask_two.as_slice(), only_host.as_slice());
    assert(r == Some((1usize, false)));
    let r = first_refused(ask_two.as_slice(), both.as_slice());
    assert(r is None);
}

}
