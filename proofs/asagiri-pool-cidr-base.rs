use vstd::prelude::*;
use vstd::arithmetic::power2::{pow2, lemma2_to64, lemma_pow2_pos};
use vstd::bits::*;

verus! {

/// `ip` with its low `host_bits` bits cleared: the first address of its network.
spec fn floor_net(ip: int, host_bits: nat) -> int {
    ip - ip % pow2(host_bits) as int
}

proof fn mask_facts(ip: u32, s: u8)
    requires s < 32,
    ensures
        (ip & (u32::MAX << s)) as int == floor_net(ip as int, s as nat),
        (ip & (u32::MAX << s)) <= ip,
        (ip & (u32::MAX << s)) as int % pow2(s as nat) as int == 0,
        ip as int - (ip & (u32::MAX << s)) < pow2(s as nat),
{
    let s32 = s as u32;
    assert((u32::MAX << s) == (u32::MAX << s32)) by (bit_vector)
        requires s < 32, s32 == s as u32;
    assert(ip & (u32::MAX << s32) == ip - (ip & (((1u32 << s32) - 1) as u32))) by (bit_vector)
        requires s32 < 32;
    assert((ip & (u32::MAX << s32)) <= ip) by (bit_vector);
    lemma_u32_pow2_no_overflow(s as nat);
    lemma_u32_shl_is_mul(1u32, s32);
    lemma_u32_low_bits_mask_is_mod(ip, s as nat);
    lemma_pow2_pos(s as nat);
    let p = pow2(s as nat) as int;
    let f = ip as int - ip as int % p;
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(ip as int, p);
    vstd::arithmetic::div_mod::lemma_mod_multiples_basic(ip as int / p, p);
    vstd::arithmetic::div_mod::lemma_mod_pos_bound(ip as int, p);
    assert(f == p * (ip as int / p));
    vstd::arithmetic::mul::lemma_mul_is_commutative(p, ip as int / p);
}

fn cidr_base(ip: u32, bits: u8) -> (result: Option<u32>)
    ensures
        result is Some == (1 <= bits <= 32),
        result matches Some(n) ==> n as int == floor_net(ip as int, (32 - bits) as nat),
        result matches Some(n) ==> n <= ip && ip - n < pow2((32 - bits) as nat),
        result matches Some(n) ==> n as int % pow2((32 - bits) as nat) as int == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof { lemma2_to64(); }
    // 172.20.0.5/16 is the network 172.20.0.0/16.
    let a = cidr_base(0xac14_0005u32, 16);
    assert(0xac14_0005int % 65536int == 5int);
    assert(a == Some(0xac14_0000u32));
    // /32 is the address itself.
    let b = cidr_base(0xc0a8_0105u32, 32);
    assert(b == Some(0xc0a8_0105u32));
    // /1 keeps the top bit only.
    let c = cidr_base(0xffff_ffffu32, 1);
    assert(0xffff_ffffint % 0x8000_0000int == 0x7fff_ffffint);
    assert(c == Some(0x8000_0000u32));
    let d = cidr_base(0x7fff_ffffu32, 1);
    assert(d == Some(0u32));
    // /0 and past /32 are refused.
    let e = cidr_base(0x0a00_0000u32, 0);
    assert(e is None);
    let f = cidr_base(0x0a00_0000u32, 33);
    assert(f is None);
    let g = cidr_base(0x0a00_0000u32, 255);
    assert(g is None);
}
}
