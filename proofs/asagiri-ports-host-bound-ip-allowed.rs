use vstd::prelude::*;
verus! {

// Only the exact loopback address passes, and only when the router predicate
// answered false for that port; any other address is refused.

fn host_bound_ip_allowed(ip: [u8; 4], port: u16, router: impl Fn(u16) -> bool) -> (result: bool)
    requires
        forall|p: u16| router.requires((p,)),
    ensures
        result ==> ip == [127u8, 0u8, 0u8, 1u8],
        result ==> router.ensures((port,), false),
        ip == [127u8, 0u8, 0u8, 1u8] && !result ==> router.ensures((port,), true),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let router = |p: u16| -> (hit: bool) ensures hit == (p == 80 || p == 443) { p == 80 || p == 443 };
    let open = host_bound_ip_allowed([127, 0, 0, 1], 5432, router);
    assert(open);
    let web = host_bound_ip_allowed([127, 0, 0, 1], 443, router);
    assert(!web);
    let lan = host_bound_ip_allowed([10, 0, 0, 1], 5432, router);
    assert(!lan);
    let other_loopback = host_bound_ip_allowed([127, 0, 0, 2], 5432, router);
    assert(!other_loopback);
    let any = host_bound_ip_allowed([0, 0, 0, 0], 5432, router);
    assert(!any);
}
}
