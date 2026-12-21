use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// No slot is left for this query: 1024 in flight, 256 from this client, or
// 16 to its own servers from this client.
spec fn full(total: usize, mine: usize, mine_own: usize, has_own: bool) -> bool {
    total >= 1024 || mine >= 256 || (has_own && mine_own >= 16)
}

fn slot_admission(total: usize, mine: usize, mine_own: usize, has_own: bool, over_tcp: bool) -> (result: Admission)
    ensures
        // The full case split.
        !full(total, mine, mine_own, has_own) ==> result == Admission::Take,
        full(total, mine, mine_own, has_own) && (has_own || over_tcp) ==> result == Admission::Servfail,
        full(total, mine, mine_own, has_own) && !has_own && !over_tcp ==> result == Admission::Drop,
        // So a slot taken leaves every count within its limit.
        result == Admission::Take ==> total + 1 <= 1024 && mine + 1 <= 256 && (has_own ==> mine_own + 1 <= 16),
        // Own queries' share is smaller than a client's.
        MAX_OWN_PER_CLIENT < MAX_PER_CLIENT,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let first = slot_admission(0, 0, 0, false, false);
    assert(first == Admission::Take);
    let last = slot_admission(1023, 255, 15, true, false);
    assert(last == Admission::Take);
    let all_full_udp = slot_admission(1024, 0, 0, false, false);
    assert(all_full_udp == Admission::Drop);
    let all_full_tcp = slot_admission(1024, 0, 0, false, true);
    assert(all_full_tcp == Admission::Servfail);
    let client_full = slot_admission(256, 256, 0, false, false);
    assert(client_full == Admission::Drop);
    let client_full_own = slot_admission(256, 256, 0, true, false);
    assert(client_full_own == Admission::Servfail);
    let own_share = slot_admission(16, 16, 16, true, false);
    assert(own_share == Admission::Servfail);
    // Without servers of its own, own-query counts do not limit it.
    let not_own = slot_admission(16, 16, 16, false, false);
    assert(not_own == Admission::Take);
    let most = slot_admission(usize::MAX, usize::MAX, usize::MAX, true, true);
    assert(most == Admission::Servfail);
}

}
