use vstd::prelude::*;
use vstd::arithmetic::power2::pow2;

verus! {

// The address as a 32-bit number, most significant octet first.
spec fn value(a: [u8; 4]) -> int {
    a[0] as int * 16777216 + a[1] as int * 65536 + a[2] as int * 256 + a[3] as int
}

// The number of addresses in one network of this prefix length.
spec fn block(prefix: u8) -> int {
    pow2((32 - prefix) as nat) as int
}

spec fn network(a: [u8; 4], prefix: u8) -> int {
    value(a) / block(prefix)
}

spec fn host(a: [u8; 4], prefix: u8) -> int {
    value(a) % block(prefix)
}

// An address a host on the network can use: not loopback (127/8), not
// multicast or reserved (224.0.0.0 and up), not the network's own address
// (host part all zeros) or its broadcast (host part all ones).
spec fn usable(a: [u8; 4], prefix: u8) -> bool {
    a[0] != 127 && a[0] < 224 && host(a, prefix) != 0 && host(a, prefix) != block(prefix) - 1
}

spec fn uplink_ok(ip: [u8; 4], prefix: u8, gateway: [u8; 4]) -> bool {
    1 <= prefix <= 30
        && value(ip) != 0
        && value(gateway) != 0
        && value(ip) != value(gateway)
        && usable(ip, prefix)
        && usable(gateway, prefix)
        && network(ip, prefix) == network(gateway, prefix)
}

proof fn be_value(a: [u8; 4])
    ensures
        ((a[0] as u32) << 24u32) | ((a[1] as u32) << 16u32) | ((a[2] as u32) << 8u32) | (a[3] as u32) == value(a),
{
    let (a0, a1, a2, a3) = (a[0], a[1], a[2], a[3]);
    assert(((a0 as u32) << 24u32) | ((a1 as u32) << 16u32) | ((a2 as u32) << 8u32) | (a3 as u32)
        == (a0 as u32) * 16777216u32 + (a1 as u32) * 65536u32 + (a2 as u32) * 256u32 + (a3 as u32)) by (bit_vector);
}

proof fn value_injective(a: [u8; 4], b: [u8; 4])
    ensures
        value(a) == value(b) <==> a == b,
        value(a) == 0 <==> (a[0] == 0 && a[1] == 0 && a[2] == 0 && a[3] == 0),
{
    let (a0, a1, a2, a3) = (a[0], a[1], a[2], a[3]);
    let (b0, b1, b2, b3) = (b[0], b[1], b[2], b[3]);
    be_value(a);
    be_value(b);
    assert(((a0 as u32) << 24u32) | ((a1 as u32) << 16u32) | ((a2 as u32) << 8u32) | (a3 as u32)
        == ((b0 as u32) << 24u32) | ((b1 as u32) << 16u32) | ((b2 as u32) << 8u32) | (b3 as u32)
        ==> a0 == b0 && a1 == b1 && a2 == b2 && a3 == b3) by (bit_vector);
    assert(((a0 as u32) << 24u32) | ((a1 as u32) << 16u32) | ((a2 as u32) << 8u32) | (a3 as u32) == 0u32
        ==> a0 == 0 && a1 == 0 && a2 == 0 && a3 == 0) by (bit_vector);
    if value(a) == value(b) {
        assert(a@ =~= b@);
        assert(a == b);
    }
}

proof fn mask_facts(x: u32, y: u32, prefix: u8)
    requires
        1 <= prefix <= 30,
    ensures
        (x & !(u32::MAX << (32 - prefix as u32))) as int == x as int % block(prefix),
        !(u32::MAX << (32 - prefix as u32)) as int == block(prefix) - 1,
        ((x & (u32::MAX << (32 - prefix as u32))) == (y & (u32::MAX << (32 - prefix as u32))))
            == (x as int / block(prefix) == y as int / block(prefix)),
{
    let s = (32 - prefix) as u32;
    assert((x & !(u32::MAX << s)) == x % (1u32 << s)) by (bit_vector) requires 2 <= s <= 31;
    assert((y & !(u32::MAX << s)) == y % (1u32 << s)) by (bit_vector) requires 2 <= s <= 31;
    assert((x & (u32::MAX << s)) == x - x % (1u32 << s)) by (bit_vector) requires 2 <= s <= 31;
    assert((y & (u32::MAX << s)) == y - y % (1u32 << s)) by (bit_vector) requires 2 <= s <= 31;
    assert(!(u32::MAX << s) == (1u32 << s) - 1) by (bit_vector) requires 2 <= s <= 31;
    vstd::bits::lemma_u32_pow2_no_overflow(s as nat);
    vstd::bits::lemma_u32_shl_is_mul(1u32, s);
    vstd::arithmetic::power2::lemma_pow2_pos(s as nat);
    let b = block(prefix);
    assert((1u32 << s) as int == b);
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(x as int, b);
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(y as int, b);
    assert((x as int - x as int % b == y as int - y as int % b) <==> (x as int / b == y as int / b)) by (nonlinear_arith)
        requires b > 0, x as int == b * (x as int / b) + x as int % b, y as int == b * (y as int / b) + y as int % b;
}

fn valid_uplink(ip: [u8; 4], prefix: u8, gateway: [u8; 4]) -> (result: bool)
    ensures
        result == uplink_ok(ip, prefix, gateway),
        result ==> 1 <= prefix <= 30,
        result ==> ip != gateway && value(ip) != 0 && value(gateway) != 0,
        result ==> network(ip, prefix) == network(gateway, prefix),
        result ==> usable(ip, prefix) && usable(gateway, prefix),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        vstd::arithmetic::power2::lemma2_to64();
    }
    // 192.168.64.2/24 through 192.168.64.1, and the smallest network, a /30.
    let ip: [u8; 4] = [192, 168, 64, 2];
    let gw: [u8; 4] = [192, 168, 64, 1];
    assert(value(ip) == 3232251906);
    assert(block(24) == 256);
    assert(host(ip, 24) == 2);
    assert(network(ip, 24) == network(gw, 24));
    let r = valid_uplink(ip, 24, gw);
    assert(r);
    let ip: [u8; 4] = [10, 0, 0, 1];
    let gw: [u8; 4] = [10, 0, 0, 2];
    assert(block(30) == 4);
    assert(host(ip, 30) == 1 && host(gw, 30) == 2);
    assert(network(ip, 30) == network(gw, 30));
    let r = valid_uplink(ip, 30, gw);
    assert(r);
    let ip: [u8; 4] = [10, 1, 2, 3];
    let gw: [u8; 4] = [100, 0, 0, 1];
    assert(block(1) == 2147483648);
    assert(network(ip, 1) == 0 && network(gw, 1) == 0);
    let r = valid_uplink(ip, 1, gw);
    assert(r);
    // The cases the SetUplink test refuses.
    let r = valid_uplink([0, 0, 0, 0], 24, [192, 168, 64, 1]);
    assert(!r);
    let r = valid_uplink([192, 168, 64, 2], 0, [192, 168, 64, 1]);
    assert(!r);
    let r = valid_uplink([192, 168, 64, 2], 31, [192, 168, 64, 1]);
    assert(!r);
    let r = valid_uplink([192, 168, 64, 2], 32, [192, 168, 64, 1]);
    assert(!r);
    let r = valid_uplink([192, 168, 64, 2], 33, [192, 168, 64, 1]);
    assert(!r);
    let r = valid_uplink([127, 0, 0, 2], 8, [127, 0, 0, 1]);
    assert(!r);
    let r = valid_uplink([224, 0, 0, 2], 24, [224, 0, 0, 1]);
    assert(!r);
    let r = valid_uplink([240, 0, 0, 2], 24, [240, 0, 0, 1]);
    assert(!r);
    let r = valid_uplink([192, 168, 64, 1], 24, [192, 168, 64, 1]);
    assert(!r);
    let r = valid_uplink([192, 168, 64, 255], 24, [192, 168, 64, 1]);
    assert(!r);
    let r = valid_uplink([192, 168, 64, 0], 24, [192, 168, 64, 1]);
    assert(!r);
    let r = valid_uplink([192, 168, 65, 2], 24, [192, 168, 64, 1]);
    assert(!r);
    // A gateway that is its network's broadcast address, and 223.x, the last usable /8.
    let r = valid_uplink([10, 0, 0, 1], 30, [10, 0, 0, 3]);
    assert(!r);
    let ip: [u8; 4] = [223, 0, 0, 2];
    let gw: [u8; 4] = [223, 0, 0, 1];
    assert(block(8) == 16777216);
    assert(host(ip, 8) == 2 && host(gw, 8) == 1);
    assert(network(ip, 8) == network(gw, 8));
    let r = valid_uplink(ip, 8, gw);
    assert(r);
}

}
