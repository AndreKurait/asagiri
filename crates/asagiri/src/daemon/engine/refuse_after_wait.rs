//! Whether a start that waited for other starts must not run its container
//! after all: Asagiri began to stop meanwhile (not already when the start was
//! claimed: Stop's signals reach the guest only for containers it knows,
//! which this one was not), or the VM is gone. Proved for every input by
//! proofs/asagiri-engine-refuse-after-wait.rs.

pub(super) fn refuse_after_wait(halted_at_claim: bool, halting: bool, vm_gone: bool) -> bool {
    (halting && !halted_at_claim) || vm_gone
}
