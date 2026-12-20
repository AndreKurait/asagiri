//! Whether a container name is `asagiri-plugin-<id>-<n>` for plugin `id`, with
//! `<n>` one or more ASCII digits: the names Asagiri gives the containers it
//! starts for that plugin, so another plugin's (`<id>-extra-<n>`) never match.

/// The start of every plugin container's name.
#[allow(clippy::byte_char_slices)]
const PLUGIN_CONTAINER_PREFIX: [u8; 15] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'p', b'l', b'u', b'g', b'i', b'n', b'-'];

#[allow(clippy::manual_is_ascii_check)]
pub(super) fn is_plugin_container_name(name: &[u8], id: &[u8]) -> bool {
    if !name.starts_with(&PLUGIN_CONTAINER_PREFIX) {
        return false;
    }
    let rest = &name[PLUGIN_CONTAINER_PREFIX.len()..];
    if !rest.starts_with(id) {
        return false;
    }
    let seq = &rest[id.len()..];
    if seq.len() < 2 || seq[0] != b'-' {
        return false;
    }
    let mut index = 1usize;
    while index < seq.len() {
        if !matches!(seq[index], b'0'..=b'9') {
            return false;
        }
        index += 1;
    }
    true
}
