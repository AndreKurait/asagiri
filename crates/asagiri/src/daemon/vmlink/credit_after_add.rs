//! A process's stdin credit after the guest reports `n` more bytes consumed
//! (vmlink.rs's `Windows::add`, which passes `asagiri_proto::INPUT_WINDOW`):
//! the credit grows by `n` but never past the window, so a guest that
//! reports more than it was sent cannot raise what may be in flight. Proved
//! for every input by proofs/asagiri-vmlink-credit-after-add.rs.

pub(super) fn credit_after_add(credit: usize, n: usize, window: usize) -> usize {
    credit.saturating_add(n).min(window)
}
