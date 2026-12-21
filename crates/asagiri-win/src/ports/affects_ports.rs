//! Whether a request, by its method and its path without the query, can
//! change published ports: POST or DELETE on anything with `/containers` in
//! its path; POST to a `/networks/` path ending in `/connect` or
//! `/disconnect`; and POST or DELETE to exactly `/asagiri/stop`,
//! `/asagiri/sleep` or `/asagiri/wake`. `at` is the parent's `bytes_at`.

/// `POST`, byte by byte.
#[allow(clippy::byte_char_slices)]
const POST: [u8; 4] = [b'P', b'O', b'S', b'T'];
/// `DELETE`, byte by byte.
#[allow(clippy::byte_char_slices)]
const DELETE: [u8; 6] = [b'D', b'E', b'L', b'E', b'T', b'E'];
/// `/containers`, byte by byte.
#[allow(clippy::byte_char_slices)]
const CONTAINERS: [u8; 11] = [b'/', b'c', b'o', b'n', b't', b'a', b'i', b'n', b'e', b'r', b's'];
/// `/networks/`, byte by byte.
#[allow(clippy::byte_char_slices)]
const NETWORKS: [u8; 10] = [b'/', b'n', b'e', b't', b'w', b'o', b'r', b'k', b's', b'/'];
/// `/connect`, byte by byte.
#[allow(clippy::byte_char_slices)]
const CONNECT: [u8; 8] = [b'/', b'c', b'o', b'n', b'n', b'e', b'c', b't'];
/// `/disconnect`, byte by byte.
#[allow(clippy::byte_char_slices)]
const DISCONNECT: [u8; 11] = [b'/', b'd', b'i', b's', b'c', b'o', b'n', b'n', b'e', b'c', b't'];
/// `/asagiri/stop`, byte by byte.
#[allow(clippy::byte_char_slices)]
const STOP: [u8; 13] = [b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'/', b's', b't', b'o', b'p'];
/// `/asagiri/sleep`, byte by byte.
#[allow(clippy::byte_char_slices)]
const SLEEP: [u8; 14] = [b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'/', b's', b'l', b'e', b'e', b'p'];
/// `/asagiri/wake`, byte by byte.
#[allow(clippy::byte_char_slices)]
const WAKE: [u8; 13] = [b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'/', b'w', b'a', b'k', b'e'];

pub(super) fn affects_ports(method: &[u8], path: &[u8], at: impl Fn(&[u8], usize, &[u8]) -> bool) -> bool {
    let post = method.len() == POST.len() && at(method, 0, POST.as_slice());
    let delete = method.len() == DELETE.len() && at(method, 0, DELETE.as_slice());
    if !post && !delete {
        return false;
    }
    let mut containers = false;
    let mut networks = false;
    let mut i = 0usize;
    while i < path.len() {
        containers = containers || at(path, i, CONTAINERS.as_slice());
        networks = networks || at(path, i, NETWORKS.as_slice());
        i += 1;
    }
    let link = (path.len() >= CONNECT.len() && at(path, path.len() - CONNECT.len(), CONNECT.as_slice()))
        || (path.len() >= DISCONNECT.len() && at(path, path.len() - DISCONNECT.len(), DISCONNECT.as_slice()));
    let control = (path.len() == STOP.len() && at(path, 0, STOP.as_slice()))
        || (path.len() == SLEEP.len() && at(path, 0, SLEEP.as_slice()))
        || (path.len() == WAKE.len() && at(path, 0, WAKE.as_slice()));
    containers || (post && networks && link) || control
}
