use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// A gateway is set when some byte of the address is nonzero.
spec fn gateway_set(gateway: [u8; 4]) -> bool {
    exists|i: int| 0 <= i < 4 && #[trigger] gateway@[i] != 0
}

fn host_etc_choice(host_process: bool, wsl_relay_active: bool, host_net: bool, gateway: [u8; 4]) -> (result: HostEtcTarget)
    ensures
        !host_process ==> result == HostEtcTarget::Keep,
        host_process && wsl_relay_active ==> result == HostEtcTarget::WslRelay,
        host_process && !wsl_relay_active && host_net ==> result == HostEtcTarget::Loopback,
        host_process && !wsl_relay_active && !host_net && gateway_set(gateway) ==> result == HostEtcTarget::Gateway,
        host_process && !wsl_relay_active && !host_net && !gateway_set(gateway) ==> result == HostEtcTarget::Keep,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let bridge = [172u8, 17, 0, 1];
    let zero = [0u8; 4];
    let last_only = [0u8, 0, 0, 1];
    let vm = host_etc_choice(false, false, false, bridge);
    assert(vm == HostEtcTarget::Keep);
    let vm_relay = host_etc_choice(false, true, true, zero);
    assert(vm_relay == HostEtcTarget::Keep);
    let linux_bridge = host_etc_choice(true, false, false, bridge);
    assert(linux_bridge == HostEtcTarget::Gateway);
    let linux_last_byte = host_etc_choice(true, false, false, last_only);
    assert(linux_last_byte == HostEtcTarget::Gateway);
    let linux_host = host_etc_choice(true, false, true, zero);
    assert(linux_host == HostEtcTarget::Loopback);
    let linux_none = host_etc_choice(true, false, false, zero);
    assert(linux_none == HostEtcTarget::Keep);
    let wsl_bridge = host_etc_choice(true, true, false, bridge);
    assert(wsl_bridge == HostEtcTarget::WslRelay);
    let wsl_host = host_etc_choice(true, true, true, zero);
    assert(wsl_host == HostEtcTarget::WslRelay);
    let wsl_none = host_etc_choice(true, true, false, zero);
    assert(wsl_none == HostEtcTarget::WslRelay);
}

}
