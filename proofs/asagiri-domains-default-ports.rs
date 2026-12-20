use vstd::prelude::*;

verus! {

/// A port from the environment, else the default.
spec fn or_default(env: Option<u16>, default: u16) -> u16 {
    match env {
        Some(port) => port,
        None => default,
    }
}

fn start_ports(dev: bool, env_http: Option<u16>, env_https: Option<u16>, defaults: (u16, u16)) -> (result: Option<(u16, u16)>)
    ensures
        dev && env_http is None ==> result is None,
        !dev && env_http is None ==> result == Some((defaults.0, or_default(env_https, defaults.1))),
        env_http matches Some(http) ==> result == Some((http, or_default(env_https, defaults.1))),
        result is Some ==> !dev || env_http is Some,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = start_ports(false, None, None, (80, 443));
    assert(r == Some((80u16, 443u16)));
    let r = start_ports(false, Some(8080), Some(8443), (80, 443));
    assert(r == Some((8080u16, 8443u16)));
    let r = start_ports(true, None, None, (80, 443));
    assert(r is None);
    let r = start_ports(true, Some(8080), Some(8443), (80, 443));
    assert(r == Some((8080u16, 8443u16)));
    let r = start_ports(true, Some(8080), None, (80, 443));
    assert(r == Some((8080u16, 443u16)));
    let r = start_ports(true, None, Some(8443), (80, 443));
    assert(r is None);
    let r = start_ports(false, None, Some(8443), (80, 443));
    assert(r == Some((80u16, 8443u16)));
}

}
