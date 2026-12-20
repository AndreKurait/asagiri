use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// A base chain on the forward hook (2) whose policy is drop (0).
spec fn drops_forwarding(hook: Option<u32>, policy: Option<u32>) -> bool {
    hook == Some(2u32) && policy == Some(0u32)
}

/// The families an nftables.conf can filter forwarding in: inet (1), ip (2)
/// and ip6 (10).
spec fn forwarding_family(family: u8) -> bool {
    family == 1 || family == 2 || family == 10
}

/// The chains the operator configures: iptables' filter FORWARD (ip and
/// ip6) and firewalld's inet table.
spec fn operators(family: u8, table: Seq<char>, name: Seq<char>) -> bool {
    ((family == 2 || family == 10) && table == "filter"@ && name == "FORWARD"@)
        || (family == 1 && table == "firewalld"@)
}

/// Asagiri's own tables (ip and ip6; an inet table named asagiri is not).
spec fn asagiris(family: u8, table: Seq<char>) -> bool {
    family != 1 && table == "asagiri"@
}

fn foreign_drop(family: u8, table: &str, name: &str, hook: Option<u32>, policy: Option<u32>) -> (result: bool)
    ensures
        result == (drops_forwarding(hook, policy) && forwarding_family(family) && !operators(family, table@, name@)
            && !asagiris(family, table@)),
        !drops_forwarding(hook, policy) ==> !result,
        !forwarding_family(family) ==> !result,
        asagiris(family, table@) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("filter");
        reveal_strlit("forward");
        reveal_strlit("FORWARD");
        reveal_strlit("asagiri");
        reveal_strlit("firewalld");
        reveal_strlit("filter_FORWARD");
        reveal_strlit("mine");
    }
    // An nftables.conf's inet filter forward with policy drop.
    let r = foreign_drop(1, "filter", "forward", Some(2), Some(0));
    assert(r);
    // The same in ip or ip6, or a chain of another name.
    let r = foreign_drop(2, "filter", "forward", Some(2), Some(0));
    assert(r);
    let r = foreign_drop(10, "mine", "FORWARD", Some(2), Some(0));
    assert(r);
    // iptables' FORWARD of policy drop is the operator's.
    let r = foreign_drop(2, "filter", "FORWARD", Some(2), Some(0));
    assert(!r);
    let r = foreign_drop(10, "filter", "FORWARD", Some(2), Some(0));
    assert(!r);
    // In inet, a chain called FORWARD is an administrator's own.
    let r = foreign_drop(1, "filter", "FORWARD", Some(2), Some(0));
    assert(r);
    // firewalld's inet chains are the operator's.
    let r = foreign_drop(1, "firewalld", "filter_FORWARD", Some(2), Some(0));
    assert(!r);
    // Asagiri's own ip and ip6 tables are not foreign; an inet one would be.
    let r = foreign_drop(2, "asagiri", "forward", Some(2), Some(0));
    assert(!r);
    let r = foreign_drop(10, "asagiri", "forward", Some(2), Some(0));
    assert(!r);
    let r = foreign_drop(1, "asagiri", "forward", Some(2), Some(0));
    assert(r);
    // Accepting, on another hook, not a base chain, another family.
    let r = foreign_drop(1, "filter", "forward", Some(2), Some(1));
    assert(!r);
    let r = foreign_drop(1, "filter", "input", Some(1), Some(0));
    assert(!r);
    let r = foreign_drop(1, "filter", "forward", None, None);
    assert(!r);
    let r = foreign_drop(7, "filter", "forward", Some(2), Some(0));
    assert(!r);
}

}
