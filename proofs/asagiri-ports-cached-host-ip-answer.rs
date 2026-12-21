use vstd::prelude::*;

verus! {

fn cached_host_ip_answer(loopback: bool, listed: bool, from_windows: bool, fresh: bool, explicit_bind: bool) -> (result: Option<bool>)
    ensures
        // Loopback is always the host's.
        loopback ==> result == Some(true),
        // A list past its TTL never answers for another address.
        !loopback && !fresh ==> result is None,
        // A yes is only for a listed address, a no only for an unlisted one.
        !loopback ==> (result == Some(true) ==> listed),
        !loopback ==> (result == Some(false) ==> !listed),
        // The mirrored-mode check answers whenever the list is fresh.
        !loopback && fresh && !explicit_bind ==> result == Some(listed),
        // An explicit bind trusts a fresh hit.
        !loopback && fresh && explicit_bind && listed ==> result == Some(true),
        // A fresh miss is final only when ipconfig.exe made the list, never for asagiri-win's push.
        !loopback && fresh && explicit_bind && !listed ==> result == (if from_windows { None::<bool> } else { Some(false) }),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let a = cached_host_ip_answer(true, false, false, false, true);
    assert(a == Some(true));
    let b = cached_host_ip_answer(true, false, true, false, false);
    assert(b == Some(true));
    let c = cached_host_ip_answer(false, true, true, false, false);
    assert(c is None);
    let d = cached_host_ip_answer(false, true, false, false, true);
    assert(d is None);
    let e = cached_host_ip_answer(false, false, true, true, false);
    assert(e == Some(false));
    let f = cached_host_ip_answer(false, true, true, true, false);
    assert(f == Some(true));
    let g = cached_host_ip_answer(false, true, true, true, true);
    assert(g == Some(true));
    let h = cached_host_ip_answer(false, false, true, true, true);
    assert(h is None);
    let i = cached_host_ip_answer(false, false, false, true, true);
    assert(i == Some(false));
}

}
