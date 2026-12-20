//! Whether a binary is a 64-bit little-endian ELF for the guest's machine:
//! the ELF magic with class ELFCLASS64 (2) and data ELFDATA2LSB (1) in bytes
//! 0..6, and `e_machine` (the little-endian u16 at byte 18) equal to
//! `machine`. Proved for every byte string by proofs/xtask-main-guest-elf.rs.

pub(super) fn guest_elf(binary: &[u8], machine: u8) -> bool {
    binary.len() >= 20
        && binary[0] == 0x7f
        && binary[1] == b'E'
        && binary[2] == b'L'
        && binary[3] == b'F'
        && binary[4] == 2
        && binary[5] == 1
        && binary[18] == machine
        && binary[19] == 0
}
