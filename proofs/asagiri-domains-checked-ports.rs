use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The port wanted for one router: the request, else the current one.
spec fn wanted(request: Option<u16>, current: u16) -> u16 {
    match request {
        Some(p) => p,
        None => current,
    }
}

/// An environment port that fixes the router at another port than `want`.
spec fn overrides(env: Option<u16>, want: u16) -> bool {
    env matches Some(p) && p != want
}

fn checked_ports(http: Option<u16>, https: Option<u16>, current: (u16, u16), env_http: Option<u16>, env_https: Option<u16>) -> (result: Result<(u16, u16), PortRefusal>)
    ensures
        (wanted(http, current.0) == 0 || wanted(https, current.1) == 0) ==> result == Err::<(u16, u16), PortRefusal>(PortRefusal::Zero),
        (wanted(http, current.0) != 0 && wanted(https, current.1) != 0 && wanted(http, current.0) == wanted(https, current.1)) ==> result == Err::<(u16, u16), PortRefusal>(PortRefusal::Same),
        (wanted(http, current.0) != 0 && wanted(https, current.1) != 0 && wanted(http, current.0) != wanted(https, current.1) && overrides(env_http, wanted(http, current.0))) ==> result == Err::<(u16, u16), PortRefusal>(PortRefusal::HttpEnv(env_http->Some_0)),
        (wanted(http, current.0) != 0 && wanted(https, current.1) != 0 && wanted(http, current.0) != wanted(https, current.1) && !overrides(env_http, wanted(http, current.0)) && overrides(env_https, wanted(https, current.1))) ==> result == Err::<(u16, u16), PortRefusal>(PortRefusal::HttpsEnv(env_https->Some_0)),
        (wanted(http, current.0) != 0 && wanted(https, current.1) != 0 && wanted(http, current.0) != wanted(https, current.1) && !overrides(env_http, wanted(http, current.0)) && !overrides(env_https, wanted(https, current.1))) ==> result == Ok::<(u16, u16), PortRefusal>((wanted(http, current.0), wanted(https, current.1))),
        result matches Ok(pair) ==> pair.0 != 0 && pair.1 != 0 && pair.0 != pair.1,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Only HTTP asked for: HTTPS stays where it is.
    let r = checked_ports(Some(8080), None, (80, 443), None, None);
    assert(r == Ok::<(u16, u16), PortRefusal>((8080u16, 443u16)));
    // Nothing asked for: the current pair.
    let r = checked_ports(None, None, (80, 443), None, None);
    assert(r == Ok::<(u16, u16), PortRefusal>((80u16, 443u16)));
    // Port 0, either one, even when the other is also wrong.
    let r = checked_ports(Some(0), Some(0), (80, 443), Some(1), None);
    assert(r == Err::<(u16, u16), PortRefusal>(PortRefusal::Zero));
    let r = checked_ports(None, None, (80, 0), None, None);
    assert(r == Err::<(u16, u16), PortRefusal>(PortRefusal::Zero));
    // The same port twice, the current HTTPS port included.
    let r = checked_ports(Some(443), None, (80, 443), None, None);
    assert(r == Err::<(u16, u16), PortRefusal>(PortRefusal::Same));
    // The environment sets HTTP elsewhere; both set elsewhere reports HTTP.
    let r = checked_ports(Some(9000), None, (18080, 443), Some(18080), Some(1));
    assert(r == Err::<(u16, u16), PortRefusal>(PortRefusal::HttpEnv(18080)));
    let r = checked_ports(None, Some(8443), (80, 443), None, Some(443));
    assert(r == Err::<(u16, u16), PortRefusal>(PortRefusal::HttpsEnv(443)));
    // An environment port equal to the wanted one is accepted.
    let r = checked_ports(Some(18080), Some(8443), (18080, 443), Some(18080), Some(8443));
    assert(r == Ok::<(u16, u16), PortRefusal>((18080u16, 8443u16)));
    // The highest port.
    let r = checked_ports(Some(65535), Some(1), (80, 443), None, None);
    assert(r == Ok::<(u16, u16), PortRefusal>((65535u16, 1u16)));
}

}
