//! Whether an integrated WSL distro (`Caller::Wsl`) may make a request.
//! Refuses the changes to `/asagiri/plugins` and everything under it (reads
//! stay open), host-level engine administration, store migration and the
//! automatic-update setting.

/// `/asagiri/plugins/`, byte by byte.
#[allow(clippy::byte_char_slices)]
const PLUGINS_DIR: [u8; 17] = [b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'/', b'p', b'l', b'u', b'g', b'i', b'n', b's', b'/'];

pub(super) fn wsl_may(method: &str, path: &str) -> bool {
    // How many leading bytes the path shares with `/asagiri/plugins/`.
    let p = path.as_bytes();
    let mut same = 0usize;
    while same < PLUGINS_DIR.len() && same < p.len() && p[same] == PLUGINS_DIR[same] {
        same += 1;
    }
    let reads = method == "GET" || method == "HEAD";
    if (path == "/asagiri/plugins" || same == PLUGINS_DIR.len()) && !reads {
        return false;
    }
    let post = method == "POST";
    let put = method == "PUT";
    let delete = method == "DELETE";
    let host_only = (post
        && (path == "/asagiri/storage"
            || path == "/asagiri/storage/check"
            || path == "/asagiri/storage/reset"
            || path == "/asagiri/storage/retry"
            || path == "/asagiri/storage/reclaim"
            || path == "/asagiri/proxy"
            || path == "/asagiri/registry-mirrors"
            || path == "/asagiri/daemon-config"
            || path == "/asagiri/domains"
            || path == "/asagiri/resources"
            || path == "/asagiri/builder"
            || path == "/asagiri/builder/update"
            || path == "/asagiri/fs-events"
            || path == "/asagiri/win-ports"
            || path == "/asagiri/wsl"
            || path == "/asagiri/keeper/stop"))
        || (put
            && (path == "/asagiri/proxy/system"
                || path == "/asagiri/addresses"
                || path == "/asagiri/roots/host"
                || path == "/asagiri/update-auto"))
        || (delete && (path == "/asagiri/storage/old" || path == "/asagiri/domains"));
    !host_only
}
