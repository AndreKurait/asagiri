//! The VM's swap in MiB (#326): `ASAGIRI_SWAP_MIB` (its trimmed bytes) when
//! `u64::from_str` reads it, else Settings → Resources, else 1 GiB, at most
//! the most Settings offers. Proved for every input by
//! proofs/asagiri-engine-swap-mib-from.rs.

/// The most swap Settings → Resources offers, in MiB.
pub const MAX_SWAP_MIB: u64 = 16 << 10;

// The prover needs the digit range as a pattern, not `is_ascii_digit`.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn swap_mib_from(env: Option<&[u8]>, configured: Option<u64>) -> u64 {
    let mut chosen = configured;
    if let Some(text) = env {
        // As `u64::from_str`: at most one `+`, then one or more digits that fit.
        let start = if text.len() > 1 && text[0] == b'+' { 1 } else { 0 };
        let mut valid = start < text.len();
        let mut value = 0u64;
        let mut index = start;
        while valid && index < text.len() {
            let b = text[index];
            if matches!(b, b'0'..=b'9') && value <= (u64::MAX - (b - b'0') as u64) / 10 {
                value = value * 10 + (b - b'0') as u64;
            } else {
                valid = false;
            }
            index += 1;
        }
        if valid {
            chosen = Some(value);
        }
    }
    std::cmp::min(chosen.unwrap_or(1024), MAX_SWAP_MIB)
}
