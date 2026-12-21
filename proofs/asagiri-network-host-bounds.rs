use vstd::prelude::*;
use vstd::arithmetic::power2::pow2;

verus! {

// The address as a number: the four bytes big-endian.
spec fn addr(b: [u8; 4]) -> int {
    b[0] as int * 0x100_0000 + b[1] as int * 0x1_0000 + b[2] as int * 0x100 + b[3] as int
}

// How many addresses a /prefix holds: 2^(32 - min(prefix, 32)).
spec fn span(prefix: u8) -> int {
    pow2((32 - (if prefix >= 32 { 32 } else { prefix as int })) as nat) as int
}

spec fn min(a: int, b: int) -> int { if a < b { a } else { b } }

spec fn max(a: int, b: int) -> int { if a > b { a } else { b } }

// The highest host part: below the subnet's broadcast address, and not past
// the top of the address space for a subnet that is not aligned.
spec fn host_limit(subnet: [u8; 4], prefix: u8) -> int {
    min(max(span(prefix) - 2, 0), 0xffff_ffff - addr(subnet))
}

// The host part a range starts at: modulo 2^32, as `wrapping_sub` gives it.
spec fn range_start(r: [u8; 4], subnet: [u8; 4]) -> int {
    if addr(r) >= addr(subnet) { addr(r) - addr(subnet) } else { addr(r) - addr(subnet) + 0x1_0000_0000 }
}

// The first and the last host part the network may hand out.
spec fn first_host(subnet: [u8; 4], ip_range: Option<([u8; 4], u8)>) -> int {
    match ip_range {
        None => 1,
        Some((r, p)) => max(range_start(r, subnet), 1),
    }
}

spec fn last_host(subnet: [u8; 4], prefix: u8, ip_range: Option<([u8; 4], u8)>) -> int {
    match ip_range {
        None => host_limit(subnet, prefix),
        Some((r, p)) => min(range_start(r, subnet) + span(p) - 1, host_limit(subnet, prefix)),
    }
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

// `1u64 << (32 - min(prefix, 32))` is the size of a /prefix.
proof fn lemma_size(prefix: u8)
    ensures
        (1u64 << (32 - (if prefix >= 32 { 32u8 } else { prefix }) as u32)) as int == span(prefix),
        1 <= span(prefix) <= 0x1_0000_0000,
        prefix < 31 ==> span(prefix) >= 4,
        prefix >= 31 ==> span(prefix) <= 2,
{
    let k = (32 - (if prefix >= 32 { 32u8 } else { prefix }) as u32) as u64;
    vstd::arithmetic::power2::lemma2_to64();
    vstd::arithmetic::power2::lemma_pow2_pos(k as nat);
    if k < 32 {
        vstd::arithmetic::power2::lemma_pow2_strictly_increases(k as nat, 32);
    }
    if k > 2 {
        vstd::arithmetic::power2::lemma_pow2_strictly_increases(2, k as nat);
    }
    if k < 2 {
        vstd::arithmetic::power2::lemma_pow2_strictly_increases(k as nat, 2);
    }
    vstd::bits::lemma_u64_shl_is_mul(1u64, k);
}

// The sizes the witnesses use.
proof fn lemma_sizes()
    ensures
        span(0) == 0x1_0000_0000, span(24) == 256, span(25) == 128, span(30) == 4, span(31) == 2, span(32) == 1, span(200) == 1,
{
    vstd::arithmetic::power2::lemma2_to64();
}

fn host_bounds(subnet: [u8; 4], prefix: u8, ip_range: Option<([u8; 4], u8)>) -> (result: Option<(u32, u32, u32)>)
    ensures
        // Some exactly when the range of host parts is not empty.
        result is Some == (first_host(subnet, ip_range) <= last_host(subnet, prefix, ip_range)),
        // The subnet's address and the first and last host part, exactly.
        result matches Some((b, f, l)) ==> b as int == addr(subnet) && f as int == first_host(subnet, ip_range)
            && l as int == last_host(subnet, prefix, ip_range),
        // Never the network address, never the broadcast one, never past u32::MAX.
        result matches Some((b, f, l)) ==> 1 <= f <= l && l as int <= span(prefix) - 2 && b as int + l as int <= 0xffff_ffff,
        // A /31, a /32 and every byte past them have no host part.
        prefix >= 31 ==> result is None,
        // Without a range an aligned subnet offers 1 to size - 2.
        prefix < 31 && ip_range is None && addr(subnet) + span(prefix) <= 0x1_0000_0000
            ==> result == Some((addr(subnet) as u32, 1u32, (span(prefix) - 2) as u32)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        lemma_sizes();
    }
    let slash24 = host_bounds([10, 5, 0, 0], 24, None);
    assert(slash24 == Some((0x0a05_0000u32, 1u32, 254u32)));
    let slash30 = host_bounds([10, 4, 0, 0], 30, None);
    assert(slash30 == Some((0x0a04_0000u32, 1u32, 2u32)));
    let slash31 = host_bounds([10, 5, 0, 0], 31, None);
    assert(slash31 is None);
    let slash32 = host_bounds([10, 5, 0, 0], 32, None);
    assert(slash32 is None);
    let far = host_bounds([10, 5, 0, 0], 255, None);
    assert(far is None);
    let everything = host_bounds([0, 0, 0, 0], 0, None);
    assert(everything == Some((0u32, 1u32, 0xffff_fffeu32)));
    let high = host_bounds([255, 255, 255, 253], 0, None);
    assert(high == Some((0xffff_fffdu32, 1u32, 2u32)));
    let top = host_bounds([255, 255, 255, 255], 0, None);
    assert(top is None);
    let below = host_bounds([10, 5, 0, 0], 24, Some(([10, 4, 0, 0], 24)));
    assert(below is None);
    let above = host_bounds([10, 5, 0, 0], 24, Some(([10, 6, 0, 0], 24)));
    assert(above is None);
    let one = host_bounds([10, 5, 0, 0], 24, Some(([10, 5, 0, 9], 200)));
    assert(one == Some((0x0a05_0000u32, 9u32, 9u32)));
    let half = host_bounds([10, 5, 0, 0], 24, Some(([10, 5, 0, 128], 25)));
    assert(half == Some((0x0a05_0000u32, 128u32, 254u32)));
    let from_zero = host_bounds([10, 5, 0, 0], 24, Some(([10, 5, 0, 0], 30)));
    assert(from_zero == Some((0x0a05_0000u32, 1u32, 3u32)));
}

}
