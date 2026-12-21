//! Whether a plugin's share record belongs to a container that stopped or
//! was removed: its key (trimmed of white space and leading `/` by the
//! caller) is the container's id, or a prefix of the id that is at least 12
//! hexadecimal digits long (a short id), or the container's name. An empty
//! id or name matches nothing, so a short key such as `a` never matches an
//! unrelated container.

// The prover reads byte ranges, not u8::is_ascii_hexdigit.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn share_is_stale(key: &[u8], cid: &[u8], cname: &[u8]) -> bool {
    let mut hex_prefix = key.len() >= 12;
    let mut i = 0;
    while hex_prefix && i < key.len() {
        hex_prefix = matches!(key[i], b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F');
        i += 1;
    }
    let match_id = !cid.is_empty() && (key == cid || (hex_prefix && cid.starts_with(key)));
    let match_name = !cname.is_empty() && key == cname;
    match_id || match_name
}
