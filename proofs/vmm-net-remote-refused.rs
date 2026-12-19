use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The VM's own subnet, 192.168.64.0/24.
spec fn in_vm_subnet(ip: [u8; 4]) -> bool {
    ip[0] == 192 && ip[1] == 168 && ip[2] == 64
}

fn remote_refused(ip: [u8; 4]) -> (result: bool)
    ensures
        // This host: 0.0.0.0/8 and 127.0.0.0/8.
        ip[0] == 0 || ip[0] == 127 ==> result,
        // Link-local, including the cloud metadata address: 169.254.0.0/16.
        ip[0] == 169 && ip[1] == 254 ==> result,
        // Multicast, reserved and broadcast: 224.0.0.0 and up.
        ip[0] >= 224 ==> result,
        // host.docker.internal.
        ip[0] == 198 && ip[1] == 19 && ip[2] == 248 && ip[3] == 254 ==> result,
        // The VM's own subnet, except the gateway 192.168.64.1.
        in_vm_subnet(ip) ==> (result <==> ip[3] != 1),
        // Every other address is allowed: none of the above refuses it.
        !(ip[0] == 0 || ip[0] == 127 || (ip[0] == 169 && ip[1] == 254) || ip[0] >= 224
            || (ip[0] == 198 && ip[1] == 19 && ip[2] == 248 && ip[3] == 254) || in_vm_subnet(ip)) ==> !result,
        // The gateway constant is the address the guest is told about.
        GW_IP[0] == 192 && GW_IP[1] == 168 && GW_IP[2] == 64 && GW_IP[3] == 1,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r1 = remote_refused([127, 0, 0, 1]);
    assert(r1);
    let r2 = remote_refused([0, 0, 0, 0]);
    assert(r2);
    let r3 = remote_refused([169, 254, 169, 254]);
    assert(r3);
    let r4 = remote_refused([224, 0, 0, 1]);
    assert(r4);
    let r5 = remote_refused([255, 255, 255, 255]);
    assert(r5);
    let r6 = remote_refused([198, 19, 248, 254]);
    assert(r6);
    let r7 = remote_refused([192, 168, 64, 7]);
    assert(r7);
    let r8 = remote_refused([192, 168, 64, 0]);
    assert(r8);
    let r9 = remote_refused([192, 168, 64, 1]);
    assert(!r9);
    let r10 = remote_refused([192, 168, 65, 7]);
    assert(!r10);
    let r11 = remote_refused([198, 19, 248, 253]);
    assert(!r11);
    let r12 = remote_refused([169, 253, 0, 1]);
    assert(!r12);
    let r13 = remote_refused([223, 255, 255, 255]);
    assert(!r13);
    let r14 = remote_refused([1, 0, 0, 0]);
    assert(!r14);
    let r15 = remote_refused([126, 255, 255, 255]);
    assert(!r15);
    let r16 = remote_refused([128, 0, 0, 0]);
    assert(!r16);
    let r17 = remote_refused([10, 1, 2, 3]);
    assert(!r17);
    let r18 = remote_refused([93, 184, 216, 34]);
    assert(!r18);
}

}
