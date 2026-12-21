//! mkswap's header, version 1, for a swap file of `len` bytes in pages of
//! `page` bytes: one page, zero but for the version (1) at 1024, the number
//! of the last page at 1028 (at most `u32::MAX`), no bad pages, and the
//! magic `SWAPSPACE2` in its last ten bytes. The two numbers are in native
//! byte order, which is little-endian on every target the agent is built
//! for (aarch64 and x86_64), and are written so.

/// The signature at the end of the first page.
const SWAP_MAGIC: [u8; 10] = [b'S', b'W', b'A', b'P', b'S', b'P', b'A', b'C', b'E', b'2'];

pub(super) fn header(len: u64, page: usize) -> Vec<u8> {
    let pages = (len / page as u64).saturating_sub(1);
    let last_page = std::cmp::min(pages, u32::MAX as u64) as u32;
    let mut h = vec![0u8; page];
    h[1024] = 1;
    h[1028] = (last_page % 256) as u8;
    h[1029] = (last_page / 256 % 256) as u8;
    h[1030] = (last_page / 65536 % 256) as u8;
    h[1031] = (last_page / 16777216) as u8;
    let mut index = 0usize;
    while index < SWAP_MAGIC.len() {
        h[page - SWAP_MAGIC.len() + index] = SWAP_MAGIC[index];
        index += 1;
    }
    h
}
