use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// 127.0.0.1, written out so the contract does not lean on the item it checks.
spec fn is_loopback(dst: [u8; 4]) -> bool {
    dst@ =~= seq![127u8, 0u8, 0u8, 1u8]
}

fn redirected_from(dst: [u8; 4], dst_port: u16, host_addr: [u8; 4], relay_port: u16) -> (result: bool)
    ensures
        result == (dst@ =~= host_addr@ || (is_loopback(dst) && dst_port != relay_port)),
        dst@ =~= host_addr@ ==> result,
        is_loopback(dst) && !(dst@ =~= host_addr@) ==> (result <==> dst_port != relay_port),
        !(dst@ =~= host_addr@) && !is_loopback(dst) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let host: [u8; 4] = [198, 19, 248, 254];
    let relay: u16 = 1026;
    let published = redirected_from(host, 8080, host, relay);
    assert(published);
    let host_relay_port = redirected_from(host, relay, host, relay);
    assert(host_relay_port);
    let loopback = redirected_from([127, 0, 0, 1], 5999, host, relay);
    assert(loopback);
    let direct = redirected_from([127, 0, 0, 1], relay, host, relay);
    assert(!direct);
    let lan = redirected_from([192, 168, 64, 2], 5999, host, relay);
    assert(!lan);
    let other_loopback = redirected_from([127, 0, 0, 2], 5999, host, relay);
    assert(!other_loopback);
    let unspecified = redirected_from([0, 0, 0, 0], relay, host, relay);
    assert(!unspecified);
    let neighbour = redirected_from([198, 19, 248, 253], 8080, host, relay);
    assert(!neighbour);
    let loopback_port_zero = redirected_from([127, 0, 0, 1], 0, host, 0);
    assert(!loopback_port_zero);
}

}
