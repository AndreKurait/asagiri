use vstd::prelude::*;

verus! {

// The address as one big-endian 32-bit number.
spec fn addr(o: [u8; 4]) -> int {
    o[0] as int * 0x100_0000 + o[1] as int * 0x1_0000 + o[2] as int * 0x100 + o[3] as int
}

// Whether the address lies in the block of `size` addresses starting at `net`.
spec fn in_block(o: [u8; 4], net: int, size: int) -> bool {
    net <= addr(o) && addr(o) < net + size
}

// The denylist as CIDR blocks.
spec fn denied(o: [u8; 4], port: u16) -> bool {
    port == 0
        || in_block(o, 0x0000_0000, 0x100_0000)   // 0.0.0.0/8
        || in_block(o, 0x7F00_0000, 0x100_0000)   // 127.0.0.0/8
        || in_block(o, 0xA9FE_0000, 0x1_0000)     // 169.254.0.0/16
        || in_block(o, 0xE000_0000, 0x1000_0000)  // 224.0.0.0/4
        || in_block(o, 0xF000_0000, 0x1000_0000)  // 240.0.0.0/4
        || addr(o) == 0xC613_F8FE                 // 198.19.248.254/32
}

fn egress_fixed_refused(o: [u8; 4], port: u16) -> (result: bool)
    ensures
        result == denied(o, port),
        port == 0 ==> result,
        o[0] == 127 ==> result,
        o[0] == 10 && port != 0 ==> !result,
        o[0] == 172 && port != 0 ==> !result,
        o[0] == 100 && port != 0 ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let loopback = egress_fixed_refused([127, 0, 0, 1], 443);
    assert(loopback);
    let loopback_top = egress_fixed_refused([127, 255, 255, 254], 443);
    assert(loopback_top);
    let unspecified = egress_fixed_refused([0, 0, 0, 0], 443);
    assert(unspecified);
    let metadata = egress_fixed_refused([169, 254, 169, 254], 443);
    assert(metadata);
    let below_link_local = egress_fixed_refused([169, 253, 255, 255], 443);
    assert(!below_link_local);
    let multicast = egress_fixed_refused([224, 0, 0, 1], 443);
    assert(multicast);
    let below_multicast = egress_fixed_refused([223, 255, 255, 255], 443);
    assert(!below_multicast);
    let broadcast = egress_fixed_refused([255, 255, 255, 255], 443);
    assert(broadcast);
    let host_internal = egress_fixed_refused([198, 19, 248, 254], 443);
    assert(host_internal);
    let host_internal_neighbour = egress_fixed_refused([198, 19, 248, 253], 443);
    assert(!host_internal_neighbour);
    let fake_ip = egress_fixed_refused([198, 18, 2, 3], 443);
    assert(!fake_ip);
    let public = egress_fixed_refused([1, 1, 1, 1], 443);
    assert(!public);
    let port_zero = egress_fixed_refused([10, 0, 5, 10], 0);
    assert(port_zero);
    let port_max = egress_fixed_refused([10, 0, 5, 10], u16::MAX);
    assert(!port_max);
}

}
