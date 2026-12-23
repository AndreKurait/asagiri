//! How long a plugin job may run, in milliseconds (api/plugins.md §2): a
//! ceiling by the job's kind (300 s for `sandbox.*`, 2 s for `check`, 60 s
//! for `action` and `command`, 10 s for any other), or the job's own
//! `timeout_ms` when it gives one, held between 500 ms and that ceiling.

/// The start of a sandbox job's kind.
#[allow(clippy::byte_char_slices)]
const SANDBOX: [u8; 8] = [b's', b'a', b'n', b'd', b'b', b'o', b'x', b'.'];

// The prover reads the comparisons, not u64::clamp.
#[allow(clippy::manual_clamp)]
pub(super) fn job_timeout_ms(kind: &[u8], timeout_ms: Option<u64>) -> u64 {
    let ceiling: u64 = if kind.starts_with(&SANDBOX) {
        300_000
    } else if matches!(kind, [b'c', b'h', b'e', b'c', b'k']) {
        2_000
    } else if matches!(kind, [b'a', b'c', b't', b'i', b'o', b'n'] | [b'c', b'o', b'm', b'm', b'a', b'n', b'd']) {
        60_000
    } else {
        10_000
    };
    match timeout_ms {
        Some(ms) if ms < 500 => 500,
        Some(ms) if ms > ceiling => ceiling,
        Some(ms) => ms,
        None => ceiling,
    }
}
