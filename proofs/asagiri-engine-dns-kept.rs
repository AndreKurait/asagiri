use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// How many of the first `i` servers are of family `fam` (true: IPv4).
spec fn same_before(v4: Seq<bool>, i: int, fam: bool) -> nat
    decreases i,
{
    if i <= 0 { 0 } else { same_before(v4, i - 1, fam) + if v4[i - 1] == fam { 1nat } else { 0nat } }
}

spec fn capped(n: nat) -> nat {
    if n < MAX_DNS_SERVERS { n } else { MAX_DNS_SERVERS as nat }
}

fn dns_kept(v4: &[bool]) -> (result: Vec<bool>)
    ensures
        result@.len() == v4@.len(),
        forall|i: int| 0 <= i < v4@.len() ==> result@[i] == (same_before(v4@, i, v4@[i]) < MAX_DNS_SERVERS),
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert(MAX_DNS_SERVERS == 3);
    let none = dns_kept(&[]);
    assert(none@.len() == 0);
    // Three IPv6, then four IPv4: the fourth IPv4 is left out, the IPv6 ones
    // take no IPv4 place.
    let mixed = dns_kept(&[false, false, false, true, true, true, true]);
    proof {
        reveal_with_fuel(same_before, 8);
    }
    assert(mixed@.len() == 7);
    assert(mixed@[0] && mixed@[1] && mixed@[2]);
    assert(mixed@[3] && mixed@[4] && mixed@[5]);
    assert(!mixed@[6]);
    // Four IPv6 and one IPv4: the fourth IPv6 is left out, the IPv4 kept.
    let six = dns_kept(&[false, false, false, false, true]);
    assert(six@.len() == 5);
    assert(six@[0] && six@[1] && six@[2]);
    assert(!six@[3]);
    assert(six@[4]);
}

}
