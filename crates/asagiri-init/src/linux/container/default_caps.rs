//! Docker's default capability set as a mask.

/// Capabilities a container keeps; Docker's default set. All others are
/// dropped from the bounding set before exec.
pub(super) const KEEP_CAPS: [u32; 14] = [
    0,  // CHOWN
    1,  // DAC_OVERRIDE
    3,  // FOWNER
    4,  // FSETID
    5,  // KILL
    6,  // SETGID
    7,  // SETUID
    8,  // SETPCAP
    10, // NET_BIND_SERVICE
    13, // NET_RAW
    18, // SYS_CHROOT
    27, // MKNOD
    29, // AUDIT_WRITE
    31, // SETFCAP
];

/// Docker's default capability set as a mask.
pub(super) fn default_caps() -> u64 {
    let mut mask = 0;
    let mut i = 0;
    while i < KEEP_CAPS.len() {
        mask |= 1 << KEEP_CAPS[i];
        i += 1;
    }
    mask
}
