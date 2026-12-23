//! The ext4 superblock fields the data disk check reads, from its 1024
//! bytes (little-endian words). Proved for every buffer by
//! proofs/init-disk-superblock-parse.rs.

/// The superblock's size in bytes.
pub(super) const EXT4_SUPER_LEN: usize = 1024;
/// `s_magic` of an ext2, ext3 or ext4 file system.
pub(super) const EXT4_SUPER_MAGIC: u16 = 0xEF53;
/// The incompat feature that adds a high word (`s_blocks_count_hi`) to the block count.
pub(super) const EXT4_FEATURE_INCOMPAT_64BIT: u32 = 0x0080;

/// `s_blocks_count` (with `s_blocks_count_hi` on a 64bit file system), the
/// block size in bytes, `s_state` and `s_feature_compat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Superblock {
    pub blocks: u64,
    pub block_size: u64,
    pub state: u16,
    pub compat: u32,
}

/// Why a superblock is refused, with the value read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Invalid {
    Magic(u16),
    LogBlockSize(u32),
}

pub(super) fn parse_superblock(sb: &[u8; EXT4_SUPER_LEN]) -> Result<Superblock, Invalid> {
    let magic = sb[0x38] as u16 + sb[0x39] as u16 * 0x100;
    if magic != EXT4_SUPER_MAGIC {
        return Err(Invalid::Magic(magic));
    }
    let log_block_size = sb[0x18] as u32 + sb[0x19] as u32 * 0x100 + sb[0x1a] as u32 * 0x1_0000 + sb[0x1b] as u32 * 0x100_0000;
    if log_block_size > 6 {
        return Err(Invalid::LogBlockSize(log_block_size));
    }
    let block_size = 1024u64 << log_block_size;
    let mut blocks = sb[0x04] as u64 + sb[0x05] as u64 * 0x100 + sb[0x06] as u64 * 0x1_0000 + sb[0x07] as u64 * 0x100_0000;
    let incompat = sb[0x60] as u32 + sb[0x61] as u32 * 0x100 + sb[0x62] as u32 * 0x1_0000 + sb[0x63] as u32 * 0x100_0000;
    if incompat & EXT4_FEATURE_INCOMPAT_64BIT != 0 {
        let high = sb[0x150] as u64 + sb[0x151] as u64 * 0x100 + sb[0x152] as u64 * 0x1_0000 + sb[0x153] as u64 * 0x100_0000;
        blocks += high * 0x1_0000_0000;
    }
    let state = sb[0x3a] as u16 + sb[0x3b] as u16 * 0x100;
    let compat = sb[0x5c] as u32 + sb[0x5d] as u32 * 0x100 + sb[0x5e] as u32 * 0x1_0000 + sb[0x5f] as u32 * 0x100_0000;
    Ok(Superblock { blocks, block_size, state, compat })
}
