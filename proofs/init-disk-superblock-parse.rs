use vstd::prelude::*;
use vstd::arithmetic::power2::*;

verus! {

/* EXECUTABLE_ITEMS */

// Little-endian 16- and 32-bit words of the superblock.
spec fn le16(s: Seq<u8>, at: int) -> int {
    s[at] + 0x100 * s[at + 1]
}

spec fn le32(s: Seq<u8>, at: int) -> int {
    s[at] + 0x100 * s[at + 1] + 0x1_0000 * s[at + 2] + 0x100_0000 * s[at + 3]
}

// The magic is ext4's and the block size is at most 64 KiB (1024 << 6).
spec fn accepted(s: Seq<u8>) -> bool {
    le16(s, 0x38) == 0xEF53 && le32(s, 0x18) <= 6
}

// s_blocks_count, plus s_blocks_count_hi * 2^32 when the 64bit incompat flag
// (0x80 of s_feature_incompat at 0x60) is set.
spec fn block_count(s: Seq<u8>) -> int {
    le32(s, 0x04) + if (le32(s, 0x60) as u32) & 0x80u32 != 0 { le32(s, 0x150) * 0x1_0000_0000 } else { 0 }
}

proof fn block_size_is_a_power(log: u32)
    requires log <= 6,
    ensures (1024u64 << log) as int == 1024 * pow2(log as nat), 1024 <= (1024u64 << log) <= 65536,
{
    lemma2_to64();
    if log == 0 {
        assert(1024u64 << 0u32 == 1024u64) by (bit_vector);
    } else if log == 1 {
        assert(1024u64 << 1u32 == 2048u64) by (bit_vector);
    } else if log == 2 {
        assert(1024u64 << 2u32 == 4096u64) by (bit_vector);
    } else if log == 3 {
        assert(1024u64 << 3u32 == 8192u64) by (bit_vector);
    } else if log == 4 {
        assert(1024u64 << 4u32 == 16384u64) by (bit_vector);
    } else if log == 5 {
        assert(1024u64 << 5u32 == 32768u64) by (bit_vector);
    } else {
        assert(1024u64 << 6u32 == 65536u64) by (bit_vector);
    }
}

fn parse_superblock(sb: &[u8; EXT4_SUPER_LEN]) -> (result: Result<Superblock, Invalid>)
    ensures
        le16(sb@, 0x38) != 0xEF53 ==> result == Err::<Superblock, Invalid>(Invalid::Magic(le16(sb@, 0x38) as u16)),
        le16(sb@, 0x38) == 0xEF53 && le32(sb@, 0x18) > 6
            ==> result == Err::<Superblock, Invalid>(Invalid::LogBlockSize(le32(sb@, 0x18) as u32)),
        accepted(sb@) == result is Ok,
        match result {
            Ok(fields) => fields.block_size as int == 1024 * pow2(le32(sb@, 0x18) as nat),
            Err(_) => true,
        },
        match result {
            Ok(fields) => 1024 <= fields.block_size <= 65536,
            Err(_) => true,
        },
        match result {
            Ok(fields) => fields.blocks as int == block_count(sb@),
            Err(_) => true,
        },
        match result {
            Ok(fields) => fields.state as int == le16(sb@, 0x3a) && fields.compat as int == le32(sb@, 0x5c),
            Err(_) => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let zero = [0u8; 1024];
    let refused = parse_superblock(&zero);
    assert(refused == Err::<Superblock, Invalid>(Invalid::Magic(0)));

    // 4096-byte blocks, 2^24 blocks, the high word 99 ignored without 64bit.
    let mut sb32 = [0u8; 1024];
    sb32[0x38] = 0x53;
    sb32[0x39] = 0xEF;
    sb32[0x3a] = 0x01;
    sb32[0x18] = 2;
    sb32[0x07] = 0x01;
    sb32[0x150] = 99;
    let parsed32 = parse_superblock(&sb32);
    proof {
        lemma2_to64();
        assert(0u32 & 0x80u32 == 0) by (bit_vector);
        assert(0x80u32 & 0x80u32 != 0) by (bit_vector);
    }
    assert(parsed32 == Ok::<Superblock, Invalid>(Superblock { blocks: 16_777_216, block_size: 4096, state: 1, compat: 0 }));

    // 64bit: (2 << 32) | 1 blocks, error state, sparse_super2.
    let mut sb64 = sb32;
    sb64[0x07] = 0;
    sb64[0x04] = 1;
    sb64[0x150] = 2;
    sb64[0x60] = 0x80;
    sb64[0x3a] = 0x03;
    sb64[0x5d] = 0x02;
    let parsed64 = parse_superblock(&sb64);
    assert(parsed64 == Ok::<Superblock, Invalid>(Superblock { blocks: 0x2_0000_0001, block_size: 4096, state: 3, compat: 0x200 }));

    // 64 KiB blocks are the largest; a shift of 7 is refused.
    let mut largest = sb32;
    largest[0x18] = 6;
    let parsed_largest = parse_superblock(&largest);
    assert(parsed_largest == Ok::<Superblock, Invalid>(Superblock { blocks: 16_777_216, block_size: 65536, state: 1, compat: 0 }));
    let mut bad_shift = sb32;
    bad_shift[0x18] = 7;
    let refused_shift = parse_superblock(&bad_shift);
    assert(refused_shift == Err::<Superblock, Invalid>(Invalid::LogBlockSize(7)));
    // A shift word whose high byte is set is refused too (not cut to a byte).
    let mut high_shift = sb32;
    high_shift[0x1b] = 1;
    let refused_high = parse_superblock(&high_shift);
    assert(refused_high == Err::<Superblock, Invalid>(Invalid::LogBlockSize(0x100_0002)));

    // The largest 64-bit count does not overflow.
    let mut full = sb64;
    full[0x04] = 0xff;
    full[0x05] = 0xff;
    full[0x06] = 0xff;
    full[0x07] = 0xff;
    full[0x150] = 0xff;
    full[0x151] = 0xff;
    full[0x152] = 0xff;
    full[0x153] = 0xff;
    let parsed_full = parse_superblock(&full);
    assert(parsed_full == Ok::<Superblock, Invalid>(Superblock { blocks: u64::MAX, block_size: 4096, state: 3, compat: 0x200 }));
}

}
