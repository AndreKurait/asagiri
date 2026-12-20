//! Whether the first bytes of a Mach-O executable have code for a CPU type:
//! a thin 64-bit binary of that type, or a universal one with a slice of it.
//! A word that would run past the bytes read counts as no match.

/// MH_MAGIC_64 read big-endian: the file is little-endian, cputype follows.
const THIN_64: u32 = 0xcffa_edfe;
/// FAT_MAGIC: big-endian, nfat_arch, then 20-byte fat_arch entries.
const FAT: u32 = 0xcafe_babe;
/// FAT_MAGIC_64: the same with 32-byte fat_arch_64 entries.
const FAT_64: u32 = 0xcafe_babf;
/// The most fat_arch entries looked at.
const MAX_SLICES: u32 = 64;

pub(super) fn has_cpu(head: &[u8], want: u32) -> bool {
    let len = head.len();
    if len < 4 {
        return false;
    }
    let magic = ((head[0] as u32) << 24) | ((head[1] as u32) << 16) | ((head[2] as u32) << 8) | (head[3] as u32);
    if magic == THIN_64 {
        return len >= 8 && ((head[4] as u32) | ((head[5] as u32) << 8) | ((head[6] as u32) << 16) | ((head[7] as u32) << 24)) == want;
    }
    let step = if magic == FAT {
        20
    } else if magic == FAT_64 {
        32
    } else {
        return false;
    };
    // Each fat_arch entry starts with its cputype.
    let count = if len >= 8 {
        std::cmp::min(((head[4] as u32) << 24) | ((head[5] as u32) << 16) | ((head[6] as u32) << 8) | (head[7] as u32), MAX_SLICES) as usize
    } else {
        0
    };
    let mut index = 0usize;
    let mut at = 8usize;
    while index < count {
        if at + 4 <= len && (((head[at] as u32) << 24) | ((head[at + 1] as u32) << 16) | ((head[at + 2] as u32) << 8) | (head[at + 3] as u32)) == want {
            return true;
        }
        index += 1;
        at += step;
    }
    false
}
