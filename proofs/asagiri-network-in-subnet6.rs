use vstd::prelude::*;
use vstd::arithmetic::power2::pow2;

verus! {

// The bytes as a big-endian number, the first `n` of them.
spec fn be(b: Seq<u8>, n: int) -> int
    decreases n,
{
    if n <= 0 { 0 } else { be(b, n - 1) * 256 + b[n - 1] as int }
}

// 256 to the n.
spec fn p256(n: int) -> int
    decreases n,
{
    if n <= 0 { 1 } else { p256(n - 1) * 256 }
}

// The address of the 16 bytes.
spec fn addr6(b: [u8; 16]) -> int {
    be(b@, 16)
}

// The prefix length that counts: 0 and every byte past 128 mean no bits.
spec fn width6(prefix: u8) -> nat {
    if prefix == 0 || prefix > 128 { 0 } else { prefix as nat }
}

// How many addresses a subnet of this prefix holds: 2^(128 - width).
spec fn block6(prefix: u8) -> int {
    pow2((128 - width6(prefix)) as nat) as int
}

// The netmask as a number: the top `width` of 128 bits set.
spec fn mask_value(prefix: u8) -> int {
    pow2(128) - block6(prefix)
}

proof fn lemma_be_bound(b: Seq<u8>, n: int)
    requires 0 <= n,
    ensures 0 <= be(b, n) < p256(n),
    decreases n,
{
    if n > 0 {
        lemma_be_bound(b, n - 1);
    }
}

proof fn lemma_p256_15()
    ensures p256(15) == 0x100_0000_0000_0000_0000_0000_0000_0000int,
{
    reveal_with_fuel(p256, 16);
}

proof fn lemma_step(x: u128, b: u128)
    requires x < 0x100_0000_0000_0000_0000_0000_0000_0000u128, b < 256,
    ensures (x << 8u128) | b == x * 256 + b,
{
    assert((x << 8u128) | b == x * 256 + b) by (bit_vector)
        requires x < 0x100_0000_0000_0000_0000_0000_0000_0000u128, b < 256;
}

proof fn lemma_pow2_128()
    ensures pow2(128) == 0x1_0000_0000_0000_0000_0000_0000_0000_0000int,
{
    vstd::arithmetic::power2::lemma2_to64();
    vstd::arithmetic::power2::lemma_pow2_adds(64, 64);
}

// A u128 with the top 128 - s bits kept is the number rounded down to 2^s.
proof fn lemma_round(x: u128, s: u128)
    requires s < 128,
    ensures
        (u128::MAX << s) as int == pow2(128) - pow2(s as nat),
        (x & (u128::MAX << s)) as int == (x as int / (pow2(s as nat) as int)) * (pow2(s as nat) as int),
{
    assert((x & (u128::MAX << s)) == ((x >> s) << s)) by (bit_vector) requires s < 128;
    vstd::bits::lemma_u128_shr_is_div(x, s);
    let q = x >> s;
    vstd::arithmetic::power2::lemma_pow2_pos(s as nat);
    assert(q as int * (pow2(s as nat) as int) <= x) by {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(x as int, pow2(s as nat) as int);
        vstd::arithmetic::div_mod::lemma_mod_pos_bound(x as int, pow2(s as nat) as int);
    }
    vstd::bits::lemma_u128_shl_is_mul(q, s);
    assert((u128::MAX << s) == u128::MAX - ((1u128 << s) - 1)) by (bit_vector) requires s < 128;
    vstd::arithmetic::power2::lemma_pow2_strictly_increases(s as nat, 128);
    lemma_pow2_128();
    vstd::bits::lemma_u128_shl_is_mul(1u128, s);
}

// Rounding down to the block is the subnet exactly when the subnet is
// aligned and the address is one of the block's.
proof fn lemma_range(x: int, y: int, d: int)
    requires 0 <= x, 0 <= y, 0 < d,
    ensures (x / d * d == y) == (y % d == 0 && y <= x < y + d),
{
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(x, d);
    vstd::arithmetic::div_mod::lemma_mod_pos_bound(x, d);
    vstd::arithmetic::mul::lemma_mul_is_commutative(d, x / d);
    vstd::arithmetic::div_mod::lemma_mod_multiples_basic(x / d, d);
    if y % d == 0 && y <= x < y + d {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(y, d);
        let k = y / d;
        vstd::arithmetic::mul::lemma_mul_is_commutative(d, k);
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(x, d, k, x - y);
    }
}

proof fn lemma_p256_mono(a: int, b: int)
    requires 0 <= a <= b,
    ensures p256(a) <= p256(b),
    decreases b - a,
{
    if a < b {
        lemma_p256_mono(a, b - 1);
        assert(p256(b - 1) >= 1) by { lemma_p256_pos(b - 1); }
    }
}

proof fn lemma_p256_pos(a: int)
    requires 0 <= a,
    ensures p256(a) >= 1,
    decreases a,
{
    if a > 0 { lemma_p256_pos(a - 1); }
}

fn mask6(prefix: u8) -> (result: u128)
    ensures
        // The top `width` of the 128 bits, exactly.
        result as int == mask_value(prefix),
        // 0 and every byte past 128 (only a bad saved file holds one): no bits.
        prefix == 0 || prefix > 128 ==> result == 0,
        // /128: every bit.
        prefix == 128 ==> result == u128::MAX,
{
/* EXECUTABLE_BODY:mask */
}

fn in_subnet6_with(ip: [u8; 16], subnet: [u8; 16], prefix: u8, mask6: impl Fn(u8) -> u128) -> (result: bool)
    requires
        forall|p: u8| mask6.requires((p,)),
        forall|p: u8, r: u128| mask6.ensures((p,), r) ==> r as int == mask_value(p),
    ensures
        // The address rounded down to the subnet's size is the subnet.
        result == (addr6(ip) / block6(prefix) * block6(prefix) == addr6(subnet)),
        // The same as a range: the subnet is aligned and the address is one of its addresses.
        result == (addr6(subnet) % block6(prefix) == 0 && addr6(subnet) <= addr6(ip) < addr6(subnet) + block6(prefix)),
        // A prefix byte of no bits: only the all-zero subnet, which holds everything.
        width6(prefix) == 0 ==> result == (addr6(subnet) == 0),
        // /128: the address itself.
        prefix == 128 ==> result == (addr6(ip) == addr6(subnet)),
{
/* EXECUTABLE_BODY:subnet */
}

proof fn lemma_sizes()
    ensures
        block6(64) == 0x1_0000_0000_0000_0000int, block6(128) == 1, block6(0) == pow2(128), block6(200) == pow2(128),
{
    vstd::arithmetic::power2::lemma2_to64();
}

fn main() {
    proof {
        lemma_sizes();
        lemma_pow2_128();
        vstd::arithmetic::power2::lemma2_to64();
        vstd::arithmetic::power2::lemma2_to64_rest();
        vstd::arithmetic::power2::lemma_pow2_adds(64, 63);
        assert(pow2(64) * pow2(63) == 0x8000_0000_0000_0000_0000_0000_0000_0000int) by (nonlinear_arith)
            requires pow2(63) == 0x8000_0000_0000_0000int, pow2(64) == 0x1_0000_0000_0000_0000int;
        assert(pow2(127) == 0x8000_0000_0000_0000_0000_0000_0000_0000int);
        assert(mask_value(1) == 0x8000_0000_0000_0000_0000_0000_0000_0000int);
    }
    let none = mask6(0);
    assert(none == 0);
    let all = mask6(128);
    assert(all == u128::MAX);
    let past = mask6(129);
    assert(past == 0);
    let far = mask6(255);
    assert(far == 0);
    let half = mask6(64);
    assert(half == 0xffff_ffff_ffff_ffff_0000_0000_0000_0000u128);
    let one = mask6(1);
    assert(one == 0x8000_0000_0000_0000_0000_0000_0000_0000u128);

    let net: [u8; 16] = [0xfd, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let host: [u8; 16] = [0xfd, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let next: [u8; 16] = [0xfd, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
    let zero: [u8; 16] = [0; 16];
    proof {
        reveal_with_fuel(be, 17);
        assert(addr6(net) == 0xfd00_0000_0000_0000_0000_0000_0000_0000int);
        assert(addr6(host) == 0xfd00_0000_0000_0000_0000_0000_0000_0001int);
        assert(addr6(next) == 0xfd00_0000_0000_0001_0000_0000_0000_0000int);
        assert(addr6(zero) == 0);
    }
    let inside = in_subnet6_with(host, net, 64, mask6);
    assert(inside);
    let outside = in_subnet6_with(next, net, 64, mask6);
    assert(!outside);
    let exact = in_subnet6_with(host, host, 128, mask6);
    assert(exact);
    let other = in_subnet6_with(host, net, 128, mask6);
    assert(!other);
    let unaligned = in_subnet6_with(host, host, 64, mask6);
    assert(!unaligned);
    let everything = in_subnet6_with(host, zero, 0, mask6);
    assert(everything);
    let bad_byte = in_subnet6_with(host, net, 200, mask6);
    assert(!bad_byte);
    let bad_byte_zero = in_subnet6_with(host, zero, 200, mask6);
    assert(bad_byte_zero);
}

}
