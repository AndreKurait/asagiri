use vstd::prelude::*;

verus! {

// The kernel's magic numbers, by their names in include/uapi/linux/magic.h
// (checked against linux-raw-sys 0.12.1, generated from that header) or, for
// the three it does not export, the kernel file that defines them.
spec const PROC_SUPER_MAGIC: u64 = 0x9fa0;
spec const SYSFS_MAGIC: u64 = 0x62656572;
spec const CGROUP_SUPER_MAGIC: u64 = 0x27e0eb;
spec const CGROUP2_SUPER_MAGIC: u64 = 0x63677270;
spec const DEBUGFS_MAGIC: u64 = 0x64626720;
spec const TRACEFS_MAGIC: u64 = 0x74726163;
spec const SECURITYFS_MAGIC: u64 = 0x73636673;
spec const BPF_FS_MAGIC: u64 = 0xcafe4a11;
spec const PSTOREFS_MAGIC: u64 = 0x6165676c;
// fs/configfs/mount.c
spec const CONFIGFS_MAGIC: u64 = 0x62656570;
spec const BINFMTFS_MAGIC: u64 = 0x42494e4d;
// fs/fuse/control.c
spec const FUSE_CTL_SUPER_MAGIC: u64 = 0x65735543;
spec const DEVPTS_SUPER_MAGIC: u64 = 0x1cd1;
// ipc/mqueue.c
spec const MQUEUE_MAGIC: u64 = 0x19800202;

spec fn kernel_filesystem(f_type: u64) -> bool {
    f_type == PROC_SUPER_MAGIC || f_type == SYSFS_MAGIC || f_type == CGROUP_SUPER_MAGIC
        || f_type == CGROUP2_SUPER_MAGIC || f_type == DEBUGFS_MAGIC || f_type == TRACEFS_MAGIC
        || f_type == SECURITYFS_MAGIC || f_type == BPF_FS_MAGIC || f_type == PSTOREFS_MAGIC
        || f_type == CONFIGFS_MAGIC || f_type == BINFMTFS_MAGIC || f_type == FUSE_CTL_SUPER_MAGIC
        || f_type == DEVPTS_SUPER_MAGIC || f_type == MQUEUE_MAGIC
}

fn kernel_magic(f_type: u64) -> (result: bool)
    ensures
        result == kernel_filesystem(f_type),
        f_type == SECURITYFS_MAGIC ==> result,
        f_type == 0x73656673 ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = kernel_magic(0x9fa0);
    assert(r);
    let r = kernel_magic(0x73636673);
    assert(r);
    let r = kernel_magic(0x19800202);
    assert(r);
    let r = kernel_magic(0xcafe4a11);
    assert(r);
    // ext4, overlayfs and tmpfs hold the container's own files.
    let r = kernel_magic(0xef53);
    assert(!r);
    let r = kernel_magic(0x794c7630);
    assert(!r);
    let r = kernel_magic(0x01021994);
    assert(!r);
    let r = kernel_magic(0);
    assert(!r);
    let r = kernel_magic(u64::MAX);
    assert(!r);
}

}
