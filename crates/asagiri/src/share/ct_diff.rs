//! The core of the constant-time secret comparison: 0 exactly when `a == b`.
//!
//! Every byte of `a` is visited whatever the contents, with no early exit, so the
//! work depends only on `a.len()`; ct_eq passes the result through black_box.
//! proofs/asagiri-share-ct-diff.rs verifies this exact function body with Verus
//! (the result, not the timing).

pub(super) fn ct_diff(a: &[u8], b: &[u8]) -> usize {
    let mut diff = (a.len() != b.len()) as usize;
    let mut i = 0;
    while i < a.len() {
        let x = a[i];
        let y = b.get(i).copied().unwrap_or(x);
        diff |= usize::from(x ^ y);
        i += 1;
    }
    diff
}
