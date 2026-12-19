use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The little-endian value of two bytes.
spec fn le16(lo: u8, hi: u8) -> int {
    lo as int + 256 * hi as int
}

/// The little-endian value of four bytes.
spec fn le32(b0: u8, b1: u8, b2: u8, b3: u8) -> int {
    b0 as int + 256 * b1 as int + 65536 * b2 as int + 16777216 * b3 as int
}

/// Whether bit `k` (value 2^k) of the non-negative integer `x` is set.
spec fn bit(x: int, k: nat) -> bool {
    (x / vstd::arithmetic::power2::pow2(k) as int) % 2 == 1
}

spec fn magic_of(sb: Seq<u8>) -> int { le16(sb[0x38], sb[0x39]) }
spec fn state_of(sb: Seq<u8>) -> int { le16(sb[0x3a], sb[0x3b]) }
spec fn compat_of(sb: Seq<u8>) -> int { le32(sb[0x5c], sb[0x5d], sb[0x5e], sb[0x5f]) }

/// The ext4 rules for a usable template, checked in this order: magic 0xEF53,
/// no error state (bit 1 of s_state), no sparse_super2 (bit 9 of
/// s_feature_compat), resize_inode present (bit 4 of s_feature_compat).
spec fn flaw(sb: Seq<u8>) -> Option<Ext4Flaw> {
    if magic_of(sb) != 0xEF53 {
        Some(Ext4Flaw::BadMagic(magic_of(sb) as u16))
    } else if bit(state_of(sb), 1) {
        Some(Ext4Flaw::ErrorState(state_of(sb) as u16))
    } else if bit(compat_of(sb), 9) {
        Some(Ext4Flaw::SparseSuper2(compat_of(sb) as u32))
    } else if !bit(compat_of(sb), 4) {
        Some(Ext4Flaw::NoResizeInode(compat_of(sb) as u32))
    } else {
        None
    }
}

proof fn lemma_le16(lo: u8, hi: u8)
    ensures ((lo as u16) | ((hi as u16) << 8u16)) as int == le16(lo, hi),
{
    assert(((lo as u16) | ((hi as u16) << 8u16)) == (lo as u16) + 256u16 * (hi as u16)) by (bit_vector);
}

proof fn lemma_le32(b0: u8, b1: u8, b2: u8, b3: u8)
    ensures
        ((b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32)) as int
            == le32(b0, b1, b2, b3),
{
    assert(((b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32))
        == (b0 as u32) + 256u32 * (b1 as u32) + 65536u32 * (b2 as u32) + 16777216u32 * (b3 as u32)) by (bit_vector);
}

/// The masks the production code tests are the bits the specification names.
proof fn lemma_masks()
    ensures
        forall|v: u16| #[trigger] (v & 0x0002u16) != 0 <==> bit(v as int, 1),
        forall|v: u32| #[trigger] (v & 0x0200u32) != 0 <==> bit(v as int, 9),
        forall|v: u32| #[trigger] (v & 0x0010u32) == 0 <==> !bit(v as int, 4),
{
    vstd::arithmetic::power2::lemma2_to64();
    assert(forall|v: u16| #[trigger] (v & 0x0002u16) != 0 <==> (v / 2u16) % 2u16 == 1u16) by (bit_vector);
    assert(forall|v: u32| #[trigger] (v & 0x0200u32) != 0 <==> (v / 512u32) % 2u32 == 1u32) by (bit_vector);
    assert(forall|v: u32| #[trigger] (v & 0x0010u32) == 0 <==> (v / 16u32) % 2u32 == 0u32) by (bit_vector);
}

fn ext4_template_flaw(sb: &[u8; 1024]) -> (result: Option<Ext4Flaw>)
    ensures
        result == flaw(sb@),
        result is None <==> (magic_of(sb@) == 0xEF53 && !bit(state_of(sb@), 1) && !bit(compat_of(sb@), 9) && bit(compat_of(sb@), 4)),
        magic_of(sb@) != 0xEF53 ==> result == Some(Ext4Flaw::BadMagic(magic_of(sb@) as u16)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof { vstd::arithmetic::power2::lemma2_to64(); }
    let mut sb = [0u8; 1024];
    let zero = ext4_template_flaw(&sb);
    assert(zero == Some(Ext4Flaw::BadMagic(0)));
    sb[0x38] = 0x53;
    sb[0x39] = 0xEF;
    sb[0x3a] = 1;
    sb[0x5c] = 0x10;
    let good = ext4_template_flaw(&sb);
    assert(good is None);
    sb[0x5d] = 0x02;
    let sparse = ext4_template_flaw(&sb);
    assert(sparse == Some(Ext4Flaw::SparseSuper2(0x0210)));
    sb[0x5d] = 0;
    sb[0x5c] = 0;
    let no_resize = ext4_template_flaw(&sb);
    assert(no_resize == Some(Ext4Flaw::NoResizeInode(0)));
    sb[0x5c] = 0x10;
    sb[0x3a] = 3;
    let error = ext4_template_flaw(&sb);
    assert(error == Some(Ext4Flaw::ErrorState(3)));
    sb[0x5f] = 0x80;
    let high = ext4_template_flaw(&sb);
    assert(high == Some(Ext4Flaw::ErrorState(3)));
    sb[0x3a] = 1;
    let high_ok = ext4_template_flaw(&sb);
    assert(high_ok is None);
    sb[0x38] = 0xEF;
    sb[0x39] = 0x53;
    let swapped = ext4_template_flaw(&sb);
    assert(swapped == Some(Ext4Flaw::BadMagic(0x53EF)));
}

}
