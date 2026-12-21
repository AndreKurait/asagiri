//! One eBPF instruction word, with every field in its own bits whatever the
//! arguments: proved for every input by proofs/init-devices-insn.rs.

/// One eBPF instruction: `code`, `dst`/`src` (4 bits each), signed `off`, `imm`.
pub(super) fn insn(code: u8, dst: u8, src: u8, off: i16, imm: i32) -> u64 {
    (code as u64)
        | ((((src << 4) | (dst & 0xf)) as u64) << 8)
        | (((off as u16) as u64) << 16)
        | (((imm as u32) as u64) << 32)
}
