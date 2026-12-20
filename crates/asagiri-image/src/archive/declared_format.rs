//! The layer format an OCI layer descriptor's `mediaType` declares, so that
//! `docker load` can refuse a layer whose magic bytes say otherwise: a
//! `+gzip`/`.gzip` suffix declares gzip, `+zstd`/`.zstd` zstd, and `.tar` an
//! uncompressed tar, checked in that order (`...tar+gzip` is gzip). The
//! suffix tests are `ends_with`, byte by byte. Proved for every media type
//! by proofs/image-archive-declared-format.rs.

/// A compression a media type declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DeclaredFormat {
    Gzip,
    Zstd,
    Tar,
}

pub(super) fn declared_format(media_type: &[u8]) -> Option<DeclaredFormat> {
    let n = media_type.len();
    let gzip = n >= 5
        && (media_type[n - 5] == b'+' || media_type[n - 5] == b'.')
        && media_type[n - 4] == b'g'
        && media_type[n - 3] == b'z'
        && media_type[n - 2] == b'i'
        && media_type[n - 1] == b'p';
    let zstd = n >= 5
        && (media_type[n - 5] == b'+' || media_type[n - 5] == b'.')
        && media_type[n - 4] == b'z'
        && media_type[n - 3] == b's'
        && media_type[n - 2] == b't'
        && media_type[n - 1] == b'd';
    let tar = n >= 4
        && media_type[n - 4] == b'.'
        && media_type[n - 3] == b't'
        && media_type[n - 2] == b'a'
        && media_type[n - 1] == b'r';
    if gzip {
        Some(DeclaredFormat::Gzip)
    } else if zstd {
        Some(DeclaredFormat::Zstd)
    } else if tar {
        Some(DeclaredFormat::Tar)
    } else {
        None
    }
}
