use vstd::prelude::*;

verus! {

/// Bit `i` (0 the lowest) of `m` is set.
spec fn bit(m: u32, i: u8) -> bool {
    (m >> i) & 1u32 == 1u32
}

/// The netmask of a /k network: its top k bits set (for k from 1 to 32).
spec fn prefix_mask(k: u8) -> u32 {
    0xffff_ffffu32 << ((32 - k) as u8)
}

/// 127.0.0.0/8 or 169.254.0.0/16.
spec fn loopback_or_link_local(addr: u32) -> bool {
    (addr >> 24u32) == 127u32 || (addr >> 16u32) == 0xa9feu32
}

proof fn lemma_mask_bit(s: u8, i: u8)
    requires s < 32, i < 32,
    ensures bit(0xffff_ffffu32 << s, i) == (i >= s),
{
    assert(((((0xffff_ffffu32 << s) >> i) & 1u32) == 1u32) == (i >= s)) by (bit_vector)
        requires s < 32, i < 32;
}

proof fn lemma_mask_nonzero(k: u8)
    requires 1 <= k <= 32,
    ensures prefix_mask(k) != 0u32, prefix_mask(k) != 0xff00_ff00u32,
{
    let s = (32 - k) as u8;
    assert((0xffff_ffffu32 << s) != 0u32 && (0xffff_ffffu32 << s) != 0xff00_ff00u32) by (bit_vector)
        requires s < 32;
}

fn interface_net(addr: u32, mask: u32) -> (result: Option<(u32, u8)>)
    ensures
        result matches Some((net, b)) ==> 1 <= b <= 32 && mask == prefix_mask(b),
        result matches Some((net, b)) ==> net == addr & mask,
        result matches Some((net, b)) ==> !loopback_or_link_local(addr),
        result matches Some((net, b)) ==> forall|k: u8| 1 <= k <= 32 && k != b ==> mask != #[trigger] prefix_mask(k),
        result is None ==> loopback_or_link_local(addr) || forall|k: u8| 1 <= k <= 32 ==> mask != #[trigger] prefix_mask(k),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // 192.168.1.5 with 255.255.255.0 is 192.168.1.0/24.
    let a = interface_net(0xc0a8_0105u32, 0xffff_ff00u32);
    proof {
        assert(prefix_mask(24) == 0xffff_ff00u32) by (bit_vector);
        assert(0xc0a8_0105u32 & 0xffff_ff00u32 == 0xc0a8_0100u32) by (bit_vector);
        assert(!loopback_or_link_local(0xc0a8_0105u32)) by (bit_vector);
    }
    assert(a == Some((0xc0a8_0100u32, 24u8)));
    // A /32 and a /1.
    let b = interface_net(0x0a00_0001u32, 0xffff_ffffu32);
    proof {
        assert(prefix_mask(32) == 0xffff_ffffu32) by (bit_vector);
        assert(0x0a00_0001u32 & 0xffff_ffffu32 == 0x0a00_0001u32) by (bit_vector);
        assert(!loopback_or_link_local(0x0a00_0001u32)) by (bit_vector);
    }
    assert(b == Some((0x0a00_0001u32, 32u8)));
    let c = interface_net(0xc000_0001u32, 0x8000_0000u32);
    proof {
        assert(prefix_mask(1) == 0x8000_0000u32) by (bit_vector);
        assert(0xc000_0001u32 & 0x8000_0000u32 == 0x8000_0000u32) by (bit_vector);
        assert(!loopback_or_link_local(0xc000_0001u32)) by (bit_vector);
    }
    assert(c == Some((0x8000_0000u32, 1u8)));
    // A zero mask and a mask with a gap give none.
    let d = interface_net(0x0a00_0001u32, 0u32);
    proof { assert forall|k: u8| 1 <= k <= 32 implies prefix_mask(k) != 0u32 by { lemma_mask_nonzero(k); } }
    assert(d is None);
    let e = interface_net(0x0a00_0001u32, 0xff00_ff00u32);
    proof { assert forall|k: u8| 1 <= k <= 32 implies prefix_mask(k) != 0xff00_ff00u32 by { lemma_mask_nonzero(k); } }
    assert(e is None);
    // Loopback and link-local addresses give none.
    let f = interface_net(0x7f00_0001u32, 0xff00_0000u32);
    proof { assert(loopback_or_link_local(0x7f00_0001u32)) by (bit_vector); }
    let g = interface_net(0xa9fe_0101u32, 0xffff_0000u32);
    proof { assert(loopback_or_link_local(0xa9fe_0101u32)) by (bit_vector); }
    assert(f is None && g is None);
}
}
