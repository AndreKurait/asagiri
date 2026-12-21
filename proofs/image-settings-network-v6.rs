use vstd::prelude::*;
use vstd::arithmetic::power2::{pow2, lemma2_to64, lemma_pow2_adds, lemma_pow2_pos};
use vstd::bits::*;

verus! {

/// `ip` with its low `host_bits` bits cleared: the first address of its network.
spec fn floor_net(ip: int, host_bits: nat) -> int {
    ip - ip % pow2(host_bits) as int
}

/// The IPv6 network of `ip` for a prefix of `bits` bits; none past 128.
spec fn net_v6(ip: u128, bits: u8) -> Option<int> {
    if bits > 128 { None } else { Some(floor_net(ip as int, (128 - bits) as nat)) }
}

proof fn edges_v6(ip: u128)
    ensures
        floor_net(ip as int, 128) == 0,
        floor_net(ip as int, 0) == ip as int,
        forall|s: nat| floor_net(ip as int, s) <= ip as int,
{
    lemma2_to64();
    lemma_pow2_adds(64, 64);
    assert(pow2(128) == 0x1_0000_0000_0000_0000_0000_0000_0000_0000nat);
    vstd::arithmetic::div_mod::lemma_small_mod(ip as nat, pow2(128));
    assert forall|s: nat| floor_net(ip as int, s) <= ip as int by {
        lemma_pow2_pos(s);
        vstd::arithmetic::div_mod::lemma_mod_pos_bound(ip as int, pow2(s) as int);
    }
}

proof fn mask_v6(ip: u128, bits: u8)
    requires bits <= 128,
    ensures
        (ip & (if bits == 0 { 0u128 } else { u128::MAX << (128 - bits) as u32 })) as int
            == floor_net(ip as int, (128 - bits) as nat),
{
    if bits == 0 {
        assert(ip & 0u128 == 0u128) by (bit_vector);
        edges_v6(ip);
    } else {
        let s = (128 - bits) as u32;
        assert(ip & (u128::MAX << s) == ip - (ip & (((1u128 << s) - 1) as u128))) by (bit_vector)
            requires s < 128;
        lemma_u128_pow2_no_overflow(s as nat);
        lemma_u128_shl_is_mul(1u128, s as u128);
        lemma_u128_low_bits_mask_is_mod(ip, s as nat);
    }
}

fn network_v6(ip: u128, bits: u8) -> (result: Option<u128>)
    ensures
        bits > 128 ==> result == None::<u128>,
        bits <= 128 ==> (result matches Some(n) && net_v6(ip, bits) == Some(n as int)),
        bits == 0 ==> result == Some(0u128),
        bits == 128 ==> result == Some(ip),
        result matches Some(n) ==> n <= ip,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // fd12::3/48 is fd12::.
    let a = network_v6(0xfd12_0000_0000_0000_0000_0000_0000_0003u128, 48);
    proof {
        lemma2_to64();
        lemma_pow2_adds(64, 16);
        assert(pow2(80) == 0x1_0000_0000_0000_0000_0000nat);
        assert(0xfd12_0000_0000_0000_0000_0000_0000_0003int % pow2(80) as int == 3int);
    }
    assert(a == Some(0xfd12_0000_0000_0000_0000_0000_0000_0000u128));
    // /0 is every address, /128 one.
    let b = network_v6(u128::MAX, 0);
    assert(b == Some(0u128));
    let c = network_v6(u128::MAX, 128);
    assert(c == Some(u128::MAX));
    // /129 is refused.
    let d = network_v6(u128::MAX, 129);
    assert(d == None::<u128>);
    let far = network_v6(0u128, 255);
    assert(far == None::<u128>);
    // /127.
    let e = network_v6(u128::MAX, 127);
    proof { assert(u128::MAX as int % 2int == 1int); }
    assert(e == Some(0xffff_ffff_ffff_ffff_ffff_ffff_ffff_fffeu128));
}

}
