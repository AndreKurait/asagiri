//! The jumps at the head of a two-way branch over a body of `then_len`
//! instructions: a conditional jump whose true edge lands on the body and
//! whose false edge lands just past it, through an unconditional jump when
//! the body is longer than a conditional one reaches. Proved for every
//! length by proofs/init-custom-seccomp-branch-jumps.rs.
//!
//! The result is `(jt, jf, far)`: the conditional jump's offsets, and the
//! offset of the unconditional jump that follows it when the body needs one.

pub(super) fn branch_jumps(then_len: usize) -> (u8, u8, Option<u32>) {
    match u8::try_from(then_len) {
        Ok(skip) => (0, skip, None),
        Err(_) => (1, 0, Some(then_len as u32)),
    }
}
