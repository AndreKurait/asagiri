//! Go's `os.FileMode` bits for a Unix `st_mode`, which the docker CLI reads
//! from the `X-Docker-Container-Path-Stat` header: the nine permission bits
//! as they are, the file type as Go's type bit (`ModeDir` 1<<31,
//! `ModeSymlink` 1<<27, `ModeDevice` 1<<26, with `ModeCharDevice` 1<<21 for
//! a character device, `ModeNamedPipe` 1<<25, `ModeSocket` 1<<24, none for a
//! regular file), and setuid, setgid and sticky as `ModeSetuid` 1<<23,
//! `ModeSetgid` 1<<22 and `ModeSticky` 1<<20.

pub(super) fn go_file_mode(mode: u32) -> u32 {
    let mut m = mode & 0o777;
    m |= match mode & 0o170000 {
        0o040000 => 1 << 31,
        0o120000 => 1 << 27,
        0o060000 => 1 << 26,
        0o020000 => (1 << 26) | (1 << 21),
        0o010000 => 1 << 25,
        0o140000 => 1 << 24,
        _ => 0,
    };
    if mode & 0o4000 != 0 {
        m |= 1 << 23;
    }
    if mode & 0o2000 != 0 {
        m |= 1 << 22;
    }
    if mode & 0o1000 != 0 {
        m |= 1 << 20;
    }
    m
}
