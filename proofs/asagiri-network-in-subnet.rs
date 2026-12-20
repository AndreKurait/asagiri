use vstd::prelude::*;
use vstd::arithmetic::power2::pow2;

verus! {

// The address as a number: the four bytes big-endian.
spec fn addr(b: [u8; 4]) -> int {
    b[0] as int * 0x100_0000 + b[1] as int * 0x1_0000 + b[2] as int * 0x100 + b[3] as int
}

// The prefix length that counts: a byte past 32 means all 32 bits.
spec fn width(prefix: u8) -> nat {
    if prefix >= 32 { 32 } else { prefix as nat }
}

// How many addresses a subnet of this prefix holds: 2^(32 - width).
spec fn block(prefix: u8) -> int {
    pow2((32 - width(prefix)) as nat) as int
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

// Two big-endian words are equal exactly when their bytes are.
proof fn lemma_same(a0: u32, a1: u32, a2: u32, a3: u32, b0: u32, b1: u32, b2: u32, b3: u32, x: u32, y: u32)
    requires
        a0 < 256, a1 < 256, a2 < 256, a3 < 256, b0 < 256, b1 < 256, b2 < 256, b3 < 256,
        x == (a0 << 24u32) | (a1 << 16u32) | (a2 << 8u32) | a3,
        y == (b0 << 24u32) | (b1 << 16u32) | (b2 << 8u32) | b3,
    ensures
        (x == y) == (a0 == b0 && a1 == b1 && a2 == b2 && a3 == b3),
        (y == 0) == (b0 == 0 && b1 == 0 && b2 == 0 && b3 == 0),
{
    assert((x == y) == (a0 == b0 && a1 == b1 && a2 == b2 && a3 == b3)) by (bit_vector)
        requires
            a0 < 256, a1 < 256, a2 < 256, a3 < 256, b0 < 256, b1 < 256, b2 < 256, b3 < 256,
            x == (a0 << 24u32) | (a1 << 16u32) | (a2 << 8u32) | a3,
            y == (b0 << 24u32) | (b1 << 16u32) | (b2 << 8u32) | b3;
    assert((y == 0) == (b0 == 0 && b1 == 0 && b2 == 0 && b3 == 0)) by (bit_vector)
        requires
            b0 < 256, b1 < 256, b2 < 256, b3 < 256,
            y == (b0 << 24u32) | (b1 << 16u32) | (b2 << 8u32) | b3;
}

proof fn lemma_masked(x: u32, y: u32, s: u32)
    requires s < 32,
    ensures
        ((x & (0xffff_ffffu32 << s)) == y) == (y % (1u32 << s) == 0 && y <= x && x - y < (1u32 << s)),
{
    assert(((x & (0xffff_ffffu32 << s)) == y) == (y % (1u32 << s) == 0 && y <= x && x - y < (1u32 << s))) by (bit_vector)
        requires s < 32;
}

// The mask the production code builds, against the address range it stands for.
proof fn lemma_mask_range(address: u32, network: u32, mask: u32, prefix: u8)
    requires
        prefix == 0 ==> mask == 0,
        prefix != 0 ==> mask == 0xffff_ffffu32 << (32 - width(prefix)) as u32,
    ensures
        ((address & mask) == network) == (network as int % block(prefix) == 0 && network <= address < network as int + block(prefix)),
{
    if prefix == 0 {
        assert((address & 0u32) == 0u32) by (bit_vector);
        vstd::arithmetic::power2::lemma2_to64();
        assert(block(prefix) == 0x1_0000_0000);
        assert((address & mask) == 0u32);
        assert((network as int % 0x1_0000_0000 == 0) == (network == 0));
    } else {
        let s = (32 - width(prefix)) as u32;
        lemma_masked(address, network, s);
        vstd::arithmetic::power2::lemma2_to64();
        vstd::arithmetic::power2::lemma_pow2_strictly_increases(s as nat, 32);
        vstd::bits::lemma_u32_shl_is_mul(1u32, s);
        assert((1u32 << s) as int == block(prefix));
        assert(mask == 0xffff_ffffu32 << s);
        assert(((address & mask) == network) == (network % (1u32 << s) == 0 && network <= address && address - network < (1u32 << s)));
    }
}

// The sizes the witnesses use.
proof fn lemma_sizes()
    ensures
        block(0) == 0x1_0000_0000, block(1) == 0x8000_0000, block(16) == 0x1_0000, block(24) == 0x100,
        block(33) == 1, block(200) == 1,
{
    vstd::arithmetic::power2::lemma2_to64();
}

fn in_subnet(ip: [u8; 4], subnet: [u8; 4], prefix: u8) -> (result: bool)
    ensures
        // The subnet is aligned to its size and the address is one of its addresses.
        result == (addr(subnet) % block(prefix) == 0 && addr(subnet) <= addr(ip) < addr(subnet) + block(prefix)),
        // /0 holds every address, but only as 0.0.0.0/0.
        prefix == 0 ==> result == (subnet[0] == 0 && subnet[1] == 0 && subnet[2] == 0 && subnet[3] == 0),
        // /32 and every byte past it: the address itself.
        prefix >= 32 ==> result == (ip[0] == subnet[0] && ip[1] == subnet[1] && ip[2] == subnet[2] && ip[3] == subnet[3]),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        lemma_sizes();
    }
    let inside = in_subnet([172, 18, 5, 9], [172, 18, 0, 0], 16);
    assert(inside);
    let next = in_subnet([172, 19, 0, 0], [172, 18, 0, 0], 16);
    assert(!next);
    let last = in_subnet([10, 0, 0, 255], [10, 0, 0, 0], 24);
    assert(last);
    let unaligned = in_subnet([10, 5, 0, 1], [10, 5, 0, 1], 24);
    assert(!unaligned);
    let exact = in_subnet([10, 5, 0, 1], [10, 5, 0, 1], 33);
    assert(exact);
    let other = in_subnet([10, 5, 0, 2], [10, 5, 0, 1], 200);
    assert(!other);
    let everything = in_subnet([8, 8, 8, 8], [0, 0, 0, 0], 0);
    assert(everything);
    let not_zero = in_subnet([8, 8, 8, 8], [8, 0, 0, 0], 0);
    assert(!not_zero);
    let top_bit = in_subnet([128, 0, 0, 1], [128, 0, 0, 0], 1);
    assert(top_bit);
    let low_half = in_subnet([127, 255, 255, 255], [128, 0, 0, 0], 1);
    assert(!low_half);
}

}
