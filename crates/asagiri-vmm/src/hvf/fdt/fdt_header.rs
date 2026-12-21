//! The ten big-endian words of a DTB v17 header: the 40-byte header, then an
//! empty 16-byte memory reservation map, then the structure block, then the
//! strings block.

/// The device tree blob magic number.
pub(super) const FDT_MAGIC: u32 = 0xd00d_feed;
/// The DTB format version written.
pub(super) const FDT_VERSION: u32 = 17;
/// The oldest DTB version a reader of this blob must support.
const FDT_LAST_COMP_VERSION: u32 = 16;
/// The memory reservation map starts right after the 40-byte header.
const OFF_MEM_RSVMAP: u32 = 40;
/// The structure block starts after the header and the one terminating 16-byte reservation entry.
const OFF_DT_STRUCT: u32 = 56;

pub(super) fn fdt_header(size_dt_struct: u32, size_dt_strings: u32) -> Option<[u32; 10]> {
    let off_dt_strings = OFF_DT_STRUCT.checked_add(size_dt_struct)?;
    let totalsize = off_dt_strings.checked_add(size_dt_strings)?;
    Some([
        FDT_MAGIC,
        totalsize,
        OFF_DT_STRUCT,
        off_dt_strings,
        OFF_MEM_RSVMAP,
        FDT_VERSION,
        FDT_LAST_COMP_VERSION,
        0, // boot_cpuid_phys
        size_dt_strings,
        size_dt_struct,
    ])
}
