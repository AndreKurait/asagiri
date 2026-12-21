//! What an archive upload (`docker cp` in, `docker load`, `docker import`)
//! is, from its first bytes. Docker accepts tar, gzip, bzip2, xz and zstd
//! there; anything that isn't compressed is tar.

/// `docker cp` into a container: the body is a tar archive, streamed to the
/// guest as it arrives.
#[derive(Debug, PartialEq)]
pub(super) enum Upload {
    Tar,
    Gzip,
    Zstd,
    Unsupported(&'static str),
}

pub(super) fn upload_compression(head: &[u8]) -> Upload {
    if head.len() >= 2 && head[0] == 0x1f && head[1] == 0x8b {
        Upload::Gzip
    } else if head.len() >= 3 && head[0] == b'B' && head[1] == b'Z' && head[2] == b'h' {
        Upload::Unsupported("bzip2")
    } else if head.len() >= 6 && head[0] == 0xfd && head[1] == b'7' && head[2] == b'z' && head[3] == b'X' && head[4] == b'Z' && head[5] == 0 {
        Upload::Unsupported("xz")
    } else if head.len() >= 4 && head[0] == 0x28 && head[1] == 0xb5 && head[2] == 0x2f && head[3] == 0xfd {
        Upload::Zstd
    } else {
        Upload::Tar
    }
}
