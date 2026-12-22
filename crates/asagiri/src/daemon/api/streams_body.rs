//! Requests whose bodies can be any size: archives and image tarballs
//! (`/images/create` is `docker import`'s; a pull's, when a client sends
//! one, is read out after it, by `http::finish_body`). They are a `PUT` of a
//! path that begins `/containers/` and ends `/archive`, a `POST` of one that
//! begins `/asagiri/containers/` and ends `/upper` (the two may overlap, as
//! `str::starts_with` and `str::ends_with` let them), and `POST /images/load`,
//! `POST /images/create` and `POST /build`.

/// `/containers/`, byte by byte.
#[allow(clippy::byte_char_slices)]
const CONTAINERS: [u8; 12] = [b'/', b'c', b'o', b'n', b't', b'a', b'i', b'n', b'e', b'r', b's', b'/'];
/// `/archive`, byte by byte.
#[allow(clippy::byte_char_slices)]
const ARCHIVE: [u8; 8] = [b'/', b'a', b'r', b'c', b'h', b'i', b'v', b'e'];
/// `/asagiri/containers/`, byte by byte.
#[allow(clippy::byte_char_slices)]
const ASAGIRI_CONTAINERS: [u8; 20] = [b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'/', b'c', b'o', b'n', b't', b'a', b'i', b'n', b'e', b'r', b's', b'/'];
/// `/upper`, byte by byte.
#[allow(clippy::byte_char_slices)]
const UPPER: [u8; 6] = [b'/', b'u', b'p', b'p', b'e', b'r'];

pub(super) fn streams_body(method: &str, path: &str) -> bool {
    let (prefix, suffix) = if method == "PUT" {
        (CONTAINERS.as_slice(), ARCHIVE.as_slice())
    } else if method == "POST" {
        if path == "/images/load" || path == "/images/create" || path == "/build" {
            return true;
        }
        (ASAGIRI_CONTAINERS.as_slice(), UPPER.as_slice())
    } else {
        return false;
    };
    let p = path.as_bytes();
    if p.len() < prefix.len() || p.len() < suffix.len() {
        return false;
    }
    let mut index = 0usize;
    while index < prefix.len() {
        if p[index] != prefix[index] {
            return false;
        }
        index += 1;
    }
    let start = p.len() - suffix.len();
    let mut at = 0usize;
    while at < suffix.len() {
        if p[start + at] != suffix[at] {
            return false;
        }
        at += 1;
    }
    true
}
