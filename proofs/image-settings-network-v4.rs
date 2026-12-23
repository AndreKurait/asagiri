use vstd::prelude::*;
use vstd::arithmetic::power2::{pow2, lemma2_to64, lemma_pow2_pos};
use vstd::bits::*;

verus! {

/// `ip` with its low `host_bits` bits cleared: the first address of its network.
spec fn floor_net(ip: int, host_bits: nat) -> int {
    ip - ip % pow2(host_bits) as int
}

/// The IPv4 network of `ip` for a prefix of `bits` bits; none past 32.
spec fn net_v4(ip: u32, bits: u8) -> Option<int> {
    if bits > 32 { None } else { Some(floor_net(ip as int, (32 - bits) as nat)) }
}

proof fn edges_v4(ip: u32)
    ensures
        floor_net(ip as int, 32) == 0,
        floor_net(ip as int, 0) == ip as int,
        forall|s: nat| floor_net(ip as int, s) <= ip as int,
{
    lemma2_to64();
    vstd::arithmetic::div_mod::lemma_small_mod(ip as nat, 0x1_0000_0000nat);
    assert forall|s: nat| floor_net(ip as int, s) <= ip as int by {
        lemma_pow2_pos(s);
        vstd::arithmetic::div_mod::lemma_mod_pos_bound(ip as int, pow2(s) as int);
    }
}

proof fn mask_v4(ip: u32, bits: u8)
    requires bits <= 32,
    ensures
        (ip & (if bits == 0 { 0u32 } else { u32::MAX << (32 - bits) as u32 })) as int
            == floor_net(ip as int, (32 - bits) as nat),
{
    if bits == 0 {
        assert(ip & 0u32 == 0u32) by (bit_vector);
        edges_v4(ip);
    } else {
        let s = (32 - bits) as u32;
        assert(ip & (u32::MAX << s) == ip - (ip & (((1u32 << s) - 1) as u32))) by (bit_vector)
            requires s < 32;
        lemma_u32_pow2_no_overflow(s as nat);
        lemma_u32_shl_is_mul(1u32, s);
        lemma_u32_low_bits_mask_is_mod(ip, s as nat);
    }
}

fn network_v4(ip: u32, bits: u8) -> (result: Option<u32>)
    ensures
        bits > 32 ==> result == None::<u32>,
        bits <= 32 ==> (result matches Some(n) && net_v4(ip, bits) == Some(n as int)),
        bits == 0 ==> result == Some(0u32),
        bits == 32 ==> result == Some(ip),
        result matches Some(n) ==> n <= ip,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // 10.9.1.8/16 is 10.9.0.0.
    let a = network_v4(0x0a090108u32, 16);
    proof {
        lemma2_to64();
        assert(0x0a090108int % 65536int == 0x0108int);
    }
    assert(a == Some(0x0a090000u32));
    // /0 is every address, /32 one.
    let b = network_v4(0xffffffffu32, 0);
    assert(b == Some(0u32));
    let c = network_v4(0x0a090108u32, 32);
    assert(c == Some(0x0a090108u32));
    // /33 is refused.
    let d = network_v4(0x0a090108u32, 33);
    assert(d == None::<u32>);
    let far = network_v4(0u32, 255);
    assert(far == None::<u32>);
    // /1 and /31.
    let e = network_v4(0xffffffffu32, 1);
    proof { assert(0xffffffffint % 0x80000000int == 0x7fffffffint); }
    assert(e == Some(0x80000000u32));
    let f = network_v4(0xffffffffu32, 31);
    proof { assert(0xffffffffint % 2int == 1int); }
    assert(f == Some(0xfffffffeu32));
}

}
