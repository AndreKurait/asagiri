//! What is wrong with a freshly formatted ext4 `data.img` template, read
//! from its primary superblock (the 1024 bytes at offset 1024 of the image).
//! The template must be clean, with `resize_inode` enabled and
//! `sparse_super2` disabled, so that both offline `resize2fs` and online
//! `EXT4_IOC_RESIZE_FS` work. Proved for every superblock by
//! proofs/xtask-main-ext4-template-flaw.rs.

/// The first check an ext4 template superblock fails, with the field it was
/// read from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Ext4Flaw {
    /// `s_magic` (little-endian u16 at 0x38) is not 0xEF53.
    BadMagic(u16),
    /// `s_state` (little-endian u16 at 0x3a) has the error bit 0x0002.
    ErrorState(u16),
    /// `s_feature_compat` (little-endian u32 at 0x5c) enables sparse_super2 (0x0200).
    SparseSuper2(u32),
    /// `s_feature_compat` lacks resize_inode (0x0010).
    NoResizeInode(u32),
}

pub(super) fn ext4_template_flaw(sb: &[u8; 1024]) -> Option<Ext4Flaw> {
    let magic = (sb[0x38] as u16) | ((sb[0x39] as u16) << 8);
    if magic != 0xEF53 {
        return Some(Ext4Flaw::BadMagic(magic));
    }
    let state = (sb[0x3a] as u16) | ((sb[0x3b] as u16) << 8);
    if state & 0x0002 != 0 {
        return Some(Ext4Flaw::ErrorState(state));
    }
    let compat = (sb[0x5c] as u32) | ((sb[0x5d] as u32) << 8) | ((sb[0x5e] as u32) << 16) | ((sb[0x5f] as u32) << 24);
    if compat & 0x0200 != 0 {
        return Some(Ext4Flaw::SparseSuper2(compat));
    }
    if compat & 0x0010 == 0 {
        return Some(Ext4Flaw::NoResizeInode(compat));
    }
    None
}
