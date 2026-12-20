use vstd::prelude::*;

verus! {

fn nfgen(family: u8, res_id: u16) -> (result: [u8; 4])
    ensures
        result[0] == family,
        result[1] == 0,
        result[2] as int == res_id as int / 256,
        result[3] as int == res_id as int % 256,
        result[2] as int * 256 + result[3] as int == res_id as int,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let nftables = nfgen(0, 10);
    assert(nftables[0] == 0u8 && nftables[1] == 0u8 && nftables[2] == 0u8 && nftables[3] == 10u8);
    let ipv6 = nfgen(10, 0);
    assert(ipv6[0] == 10u8 && ipv6[1] == 0u8 && ipv6[2] == 0u8 && ipv6[3] == 0u8);
    let high = nfgen(2, 0x1234);
    assert(high[2] == 0x12u8 && high[3] == 0x34u8);
    let top = nfgen(u8::MAX, u16::MAX);
    assert(top[0] == 0xffu8 && top[1] == 0u8 && top[2] == 0xffu8 && top[3] == 0xffu8);
}

}
