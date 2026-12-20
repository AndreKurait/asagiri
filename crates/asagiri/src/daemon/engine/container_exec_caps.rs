//! The capabilities an exec starts from, as Docker gives them: a container
//! created `--privileged` has them all; any other has its own set (0 is the
//! guest's default set). `exec --privileged` is the PRIVILEGED flag, which
//! gives all of them in the guest whatever this says. Proved for every input
//! by proofs/asagiri-engine-container-exec-caps.rs.

/// Every capability the guest's kernel has (CAP_CHECKPOINT_RESTORE, 40, is
/// the last), as a mask: the low 41 bits.
pub(super) const ALL_CAPS: u64 = !(u64::MAX << 41);

pub(super) fn container_exec_caps(privileged: bool, caps: u64) -> u64 {
    if privileged { ALL_CAPS } else { caps }
}
