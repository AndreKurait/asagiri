use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The coalesced types, in COALESCED's order.
spec fn coalesced() -> Seq<&'static str> {
    seq!["lists", "vm", "state", "status", "dockersock", "docker_state", "usage", "storage", "domains", "prefs", "k8s", "builds", "volumesizes", "diskusage", "updatestate"]
}

/// One of the fifteen replaceable latest-state types.
spec fn replaceable(t: Seq<char>) -> bool {
    t == "lists"@ || t == "vm"@ || t == "state"@ || t == "status"@ || t == "dockersock"@
        || t == "docker_state"@ || t == "usage"@ || t == "storage"@ || t == "domains"@ || t == "prefs"@
        || t == "k8s"@ || t == "builds"@ || t == "volumesizes"@ || t == "diskusage"@ || t == "updatestate"@
}

fn coalesce_key_for_type(ty: &str) -> (result: Option<&'static str>)
    ensures
        result is Some <==> replaceable(ty@),
        result matches Some(key) ==> key@ == ty@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("lists");
        reveal_strlit("vm");
        reveal_strlit("state");
        reveal_strlit("status");
        reveal_strlit("dockersock");
        reveal_strlit("docker_state");
        reveal_strlit("usage");
        reveal_strlit("storage");
        reveal_strlit("domains");
        reveal_strlit("prefs");
        reveal_strlit("k8s");
        reveal_strlit("builds");
        reveal_strlit("volumesizes");
        reveal_strlit("diskusage");
        reveal_strlit("updatestate");
        reveal_strlit("logs");
        reveal_strlit("notice");
        reveal_strlit("Lists");
        reveal_strlit("");
    }
    let r = coalesce_key_for_type("lists");
    assert(r matches Some(k) && k@ == "lists"@);
    let r = coalesce_key_for_type("updatestate");
    assert(r matches Some(k) && k@ == "updatestate"@);
    let r = coalesce_key_for_type("docker_state");
    assert(r matches Some(k) && k@ == "docker_state"@);
    let r = coalesce_key_for_type("logs");
    assert(r is None);
    let r = coalesce_key_for_type("notice");
    assert(r is None);
    let r = coalesce_key_for_type("Lists");
    assert(r is None);
    let r = coalesce_key_for_type("");
    assert(r is None);
}

}
