use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn boundary_verdict(host: Seen, origin: Seen, fetch_site: Seen, mutation: bool) -> (result: Verdict)
    ensures
        (result == Verdict::Misdirected) == (host != Seen::Expected),
        (result == Verdict::Allowed) == (host == Seen::Expected && fetch_site != Seen::Unexpected
            && (origin == Seen::Expected || (origin == Seen::Absent && !mutation))),
        (result == Verdict::Forbidden) == (host == Seen::Expected && (fetch_site == Seen::Unexpected
            || origin == Seen::Unexpected || (mutation && origin != Seen::Expected))),
        mutation && result == Verdict::Allowed ==> origin == Seen::Expected,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // a read with only the local Host passes; the same as a mutation does not
    let r = boundary_verdict(Seen::Expected, Seen::Absent, Seen::Absent, false);
    assert(r == Verdict::Allowed);
    let r = boundary_verdict(Seen::Expected, Seen::Absent, Seen::Absent, true);
    assert(r == Verdict::Forbidden);
    let r = boundary_verdict(Seen::Expected, Seen::Expected, Seen::Expected, true);
    assert(r == Verdict::Allowed);
    // a foreign or duplicated Origin, even on a read
    let r = boundary_verdict(Seen::Expected, Seen::Unexpected, Seen::Absent, false);
    assert(r == Verdict::Forbidden);
    // a rebinding Host comes first, whatever else the request holds
    let r = boundary_verdict(Seen::Unexpected, Seen::Expected, Seen::Expected, false);
    assert(r == Verdict::Misdirected);
    let r = boundary_verdict(Seen::Absent, Seen::Unexpected, Seen::Unexpected, true);
    assert(r == Verdict::Misdirected);
    // a same-site fetch is not same-origin
    let r = boundary_verdict(Seen::Expected, Seen::Absent, Seen::Unexpected, false);
    assert(r == Verdict::Forbidden);
}

}
