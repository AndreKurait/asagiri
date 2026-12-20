use vstd::prelude::*;
use vstd::arithmetic::power2::{pow2, lemma2_to64, lemma_pow2_pos};
use vstd::bits::*;

verus! {

/// `ip` with its low `host_bits` bits cleared: the first address of its network.
spec fn floor_net(ip: int, host_bits: nat) -> int {
    ip - ip % pow2(host_bits) as int
}

/// A pool of `bits` whose addresses start with those of `ip` lies inside
/// 10.0.0.0/8, 172.16.0.0/12 or 192.168.0.0/16: it is at least as long as
/// that range's prefix and the range's leading 8, 12 or 16 bits are ip's.
spec fn private_pool(ip: int, bits: u8) -> bool {
    (bits >= 8 && ip / 0x100_0000 == 10)
        || (bits >= 12 && ip / 0x10_0000 == 0xac1)
        || (bits >= 16 && ip / 0x1_0000 == 0xc0a8)
}

proof fn mask_facts(ip: u32, s: u32)
    requires s < 32,
    ensures
        (ip & (u32::MAX << s)) as int == floor_net(ip as int, s as nat),
        (ip & (u32::MAX << s)) <= ip,
        (ip & (u32::MAX << s)) as int % pow2(s as nat) as int == 0,
{
    assert(ip & (u32::MAX << s) == ip - (ip & (((1u32 << s) - 1) as u32))) by (bit_vector)
        requires s < 32;
    assert((ip & (u32::MAX << s)) <= ip) by (bit_vector);
    lemma_u32_pow2_no_overflow(s as nat);
    lemma_u32_shl_is_mul(1u32, s);
    lemma_u32_low_bits_mask_is_mod(ip, s as nat);
    lemma_pow2_pos(s as nat);
    let p = pow2(s as nat) as int;
    let f = ip as int - ip as int % p;
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(ip as int, p);
    vstd::arithmetic::div_mod::lemma_mod_multiples_basic(ip as int / p, p);
    assert(f == p * (ip as int / p));
    vstd::arithmetic::mul::lemma_mul_is_commutative(p, ip as int / p);
}

// Clearing at most 16, 20 or 24 low bits keeps the leading 16, 12 or 8.
proof fn top_bits(ip: u32, base: u32, s: u32)
    requires s <= 24, base == ip & (u32::MAX << s),
    ensures
        (base >> 24u32 == 10u32) == (ip as int / 0x100_0000 == 10),
        s <= 20 ==> (base >> 20u32 == 0xac1u32) == (ip as int / 0x10_0000 == 0xac1),
        s <= 16 ==> (base >> 16u32 == 0xc0a8u32) == (ip as int / 0x1_0000 == 0xc0a8),
{
    assert((base >> 24u32 == 10u32) == (ip / 0x100_0000u32 == 10u32)) by (bit_vector)
        requires s <= 24, base == ip & (0xffff_ffffu32 << s);
    if s <= 20 {
        assert((base >> 20u32 == 0xac1u32) == (ip / 0x10_0000u32 == 0xac1u32)) by (bit_vector)
            requires s <= 20, base == ip & (0xffff_ffffu32 << s);
    }
    if s <= 16 {
        assert((base >> 16u32 == 0xc0a8u32) == (ip / 0x1_0000u32 == 0xc0a8u32)) by (bit_vector)
            requires s <= 16, base == ip & (0xffff_ffffu32 << s);
    }
}

fn private_base(ip: u32, bits: u8) -> (result: Option<u32>)
    ensures
        result is Some == (8 <= bits <= 24 && private_pool(ip as int, bits)),
        result matches Some(n) ==> n as int == floor_net(ip as int, (32 - bits) as nat),
        result matches Some(n) ==> n <= ip && n as int % pow2((32 - bits) as nat) as int == 0,
        bits < 8 || bits > 24 ==> result is None,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof { lemma2_to64(); }
    // 10.200.3.4/16 is the pool 10.200.0.0/16.
    let a = private_base(0x0ac8_0304u32, 16);
    assert(0x0ac8_0304int % 65536int == 0x0304int);
    assert(a == Some(0x0ac8_0000u32));
    // 10.0.0.0/8, the whole range, and a /24 at its end.
    let b = private_base(0x0a00_0000u32, 8);
    assert(b is Some);
    let c = private_base(0x0aff_ff01u32, 24);
    assert(c is Some);
    // 172.16.0.0/12 holds 172.16-31; /11 is too wide, 172.32 is outside.
    let d = private_base(0xac1f_0000u32, 12);
    assert(d is Some);
    let e = private_base(0xac10_0000u32, 11);
    assert(e is None);
    let f = private_base(0xac20_0000u32, 16);
    assert(f is None);
    // 192.168.0.0/16; /15 is too wide, 192.169 is outside.
    let g = private_base(0xc0a8_0000u32, 16);
    assert(g is Some);
    let h = private_base(0xc0a8_0000u32, 15);
    assert(h is None);
    let i = private_base(0xc0a9_0000u32, 24);
    assert(i is None);
    // Public, and out of /8 to /24.
    let j = private_base(0x0808_0808u32, 24);
    assert(j is None);
    let k = private_base(0x0a00_0000u32, 7);
    assert(k is None);
    let l = private_base(0x0a00_0000u32, 25);
    assert(l is None);
    let m = private_base(0x0a00_0000u32, 255);
    assert(m is None);
}
}
