//! Whether a statfs `f_type` is one of the kernel's own filesystems: proc,
//! sysfs and what is mounted under them (cgroup, debugfs, tracefs,
//! securityfs, bpf, pstore, configfs, binfmt_misc, fusectl), devpts and
//! mqueue, by the magic numbers the kernel gives them.

pub(super) fn kernel_magic(f_type: u64) -> bool {
    matches!(
        f_type,
        0x9fa0 // proc
            | 0x6265_6572 // sysfs
            | 0x0027_e0eb // cgroup
            | 0x6367_7270 // cgroup2
            | 0x6462_6720 // debugfs
            | 0x7472_6163 // tracefs
            | 0x7363_6673 // securityfs
            | 0xcafe_4a11 // bpf
            | 0x6165_676c // pstore
            | 0x6265_6570 // configfs
            | 0x4249_4e4d // binfmt_misc
            | 0x6573_5543 // fusectl
            | 0x1cd1 // devpts
            | 0x1980_0202 // mqueue
    )
}
