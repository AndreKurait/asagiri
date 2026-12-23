//! An exec's own capabilities (a CRI exec's), only ever fewer than the
//! container's; none asked for keeps the container's. Bit 63 says "none".
//! `default` is the guest's default set, which a container's 0 stands for.
//! Proved for every input by proofs/asagiri-engine-exec-caps-within.rs.

pub(super) fn exec_caps_within(container: u64, asked: Option<u64>, default: u64) -> u64 {
    match asked {
        None => container,
        Some(c) => {
            let base = if container == 0 { default } else { container };
            match c & base & !(1u64 << 63) {
                0 => 1u64 << 63,
                k => k,
            }
        }
    }
}
