//! Whether the kernel hands a program to Rosetta: Apple's binfmt_misc
//! entry compares the first 20 bytes of the file with its magic, both
//! sides masked.

/// The first 20 bytes of an x86-64 ELF executable or shared object, and the
/// bits of them that are compared: Apple's binfmt entry for Rosetta.
pub(super) const MAGIC: [u8; 20] = [0x7f, b'E', b'L', b'F', 0x02, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x3e, 0x00];
pub(super) const MASK: [u8; 20] = [0xff, 0xff, 0xff, 0xff, 0xff, 0xfe, 0xfe, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe, 0xff, 0xff, 0xff];

/// Whether the kernel hands a file starting with `head` to Rosetta: as
/// binfmt_misc compares, both sides masked.
pub(super) fn translated(head: &[u8]) -> bool {
    if head.len() < MAGIC.len() {
        return false;
    }
    let mut index = 0usize;
    while index < MAGIC.len() {
        if head[index] & MASK[index] != MAGIC[index] & MASK[index] {
            return false;
        }
        index += 1;
    }
    true
}
