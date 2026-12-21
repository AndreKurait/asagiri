//! The memory the VM runs with, as Settings shows it. Linux reports less
//! than WSL gave it: the kernel keeps some back, 1.2 GB of 64 GB, more than
//! rounding up to a whole GB makes good, and Settings said "up to 63 GB"
//! and offered a restart that changed nothing. Up to a sixteenth under
//! the setting is the setting; anything else is rounded up to a whole GB.
//! `running_mib` is MemTotal in KiB shifted right by 10, so it is at most
//! `u64::MAX >> 10` and neither sum below can overflow.

// The rounding up is spelled out because the prover has no model of div_ceil.
#[allow(clippy::manual_div_ceil)]
pub(super) fn as_set(running_mib: u64, set_mib: u64) -> u64 {
    if running_mib <= set_mib && running_mib + set_mib / 16 >= set_mib {
        set_mib
    } else {
        (running_mib + 1023) / 1024 * 1024
    }
}
