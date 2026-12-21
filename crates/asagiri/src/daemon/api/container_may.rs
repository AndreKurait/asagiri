//! Whether a container's connection (`Caller::Container`) may make a request.
//! `/asagiri/plugins` and everything under it is refused for every method.
//! Of Asagiri's other endpoints (`/asagiri` and everything under it) a
//! container may make the GETs and HEADs, and of those that change something
//! only `POST /asagiri/wake`: starting the VM it already runs in
//! (`asagiri start` in a container's shell). Every other one (the settings,
//! Stop, Sleep, ports, USB, the builder's limits, and any added later) is for
//! this machine's programs only, as Docker's API has nothing that changes the
//! engine's own settings. Docker's own endpoints are left to the engine.

/// `/asagiri/plugins/`, byte by byte; its first `ASAGIRI_DIR_LEN` bytes are
/// `/asagiri/`.
#[allow(clippy::byte_char_slices)]
const PLUGINS_DIR: [u8; 17] = [b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'/', b'p', b'l', b'u', b'g', b'i', b'n', b's', b'/'];

/// The length of `/asagiri/`.
const ASAGIRI_DIR_LEN: usize = 9;

pub(super) fn container_may(method: &str, path: &str) -> bool {
    // How many leading bytes the path shares with `/asagiri/plugins/`.
    let p = path.as_bytes();
    let mut same = 0usize;
    while same < PLUGINS_DIR.len() && same < p.len() && p[same] == PLUGINS_DIR[same] {
        same += 1;
    }
    if path == "/asagiri/plugins" || same == PLUGINS_DIR.len() {
        return false;
    }
    let asagiri = path == "/asagiri" || same >= ASAGIRI_DIR_LEN;
    !asagiri || method == "GET" || method == "HEAD" || (method == "POST" && path == "/asagiri/wake")
}
