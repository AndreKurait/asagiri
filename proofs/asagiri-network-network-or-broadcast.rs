use vstd::prelude::*;
use vstd::arithmetic::power2::pow2;

verus! {

// The address as a number: the four bytes big-endian.
spec fn addr(b: [u8; 4]) -> int {
    b[0] as int * 0x100_0000 + b[1] as int * 0x1_0000 + b[2] as int * 0x100 + b[3] as int
}

// The host part of `ip` in the subnet starting at `net`, modulo 2^32
// (an address below the subnet wraps around, as `wrapping_sub` does).
spec fn host(ip: [u8; 4], net: [u8; 4]) -> int {
    (addr(ip) - addr(net)) % 0x1_0000_0000
}

// The host part of the broadcast address of a /prefix: all 32 - prefix low bits set.
spec fn broadcast(prefix: u8) -> int {
    pow2((32 - prefix) as nat) - 1
}

proof fn lemma_be(b0: u32, b1: u32, b2: u32, b3: u32, x: u32)
    requires
        b0 < 256, b1 < 256, b2 < 256, b3 < 256,
        x == (b0 << 24u32) | (b1 << 16u32) | (b2 << 8u32) | b3,
    ensures
        x as int == b0 as int * 0x100_0000 + b1 as int * 0x1_0000 + b2 as int * 0x100 + b3 as int,
{
    assert(x == b0 * 0x100_0000 + b1 * 0x1_0000 + b2 * 0x100 + b3) by (bit_vector)
        requires
            b0 < 256, b1 < 256, b2 < 256, b3 < 256,
            x == (b0 << 24u32) | (b1 << 16u32) | (b2 << 8u32) | b3;
}

// `u32::MAX >> s` is the number with the 32 - s low bits set.
proof fn lemma_ones(s: u32)
    requires s < 32,
    ensures (0xffff_ffffu32 >> s) as int == pow2((32 - s) as nat) - 1,
{
    let t = (32 - s) as u64;
    assert(((0xffff_ffffu32 >> s) as u64) + 1 == (1u64 << t)) by (bit_vector)
        requires s < 32, t == 32 - s;
    vstd::arithmetic::power2::lemma2_to64();
    vstd::arithmetic::power2::lemma_pow2_strictly_increases(t as nat, 64);
    vstd::bits::lemma_u64_shl_is_mul(1u64, t);
}

// The sizes the witnesses use.
proof fn lemma_sizes()
    ensures
        broadcast(0) == 0xffff_ffff, broadcast(24) == 255, broadcast(30) == 3, broadcast(8) == 0xff_ffff,
{
    vstd::arithmetic::power2::lemma2_to64();
}

fn network_or_broadcast(ip: [u8; 4], net: [u8; 4], prefix: u8) -> (result: bool)
    ensures
        // Below /31: exactly the subnet's first and last host parts.
        prefix < 31 ==> result == (host(ip, net) == 0 || host(ip, net) == broadcast(prefix)),
        // A /31, a /32 and every byte past it have neither.
        prefix >= 31 ==> !result,
        // The subnet's own address is always refused below /31.
        prefix < 31 && ip == net ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        lemma_sizes();
    }
    let network = network_or_broadcast([10, 5, 0, 0], [10, 5, 0, 0], 24);
    assert(network);
    let broadcast24 = network_or_broadcast([10, 5, 0, 255], [10, 5, 0, 0], 24);
    assert(broadcast24);
    let first = network_or_broadcast([10, 5, 0, 1], [10, 5, 0, 0], 24);
    assert(!first);
    let last = network_or_broadcast([10, 5, 0, 254], [10, 5, 0, 0], 24);
    assert(!last);
    let past = network_or_broadcast([10, 5, 1, 0], [10, 5, 0, 0], 24);
    assert(!past);
    let slash30 = network_or_broadcast([10, 4, 0, 3], [10, 4, 0, 0], 30);
    assert(slash30);
    let host30 = network_or_broadcast([10, 4, 0, 2], [10, 4, 0, 0], 30);
    assert(!host30);
    let slash31 = network_or_broadcast([10, 5, 0, 0], [10, 5, 0, 0], 31);
    assert(!slash31);
    let slash31_other = network_or_broadcast([10, 5, 0, 1], [10, 5, 0, 0], 31);
    assert(!slash31_other);
    let slash32 = network_or_broadcast([10, 5, 0, 0], [10, 5, 0, 0], 32);
    assert(!slash32);
    let far = network_or_broadcast([10, 5, 0, 0], [10, 5, 0, 0], 255);
    assert(!far);
    let zero = network_or_broadcast([0, 0, 0, 0], [0, 0, 0, 0], 0);
    assert(zero);
    let all_ones = network_or_broadcast([255, 255, 255, 255], [0, 0, 0, 0], 0);
    assert(all_ones);
    // Below the subnet: the host part wraps, it is not the broadcast one.
    let below = network_or_broadcast([10, 4, 255, 255], [10, 5, 0, 0], 24);
    assert(!below);
}

}
