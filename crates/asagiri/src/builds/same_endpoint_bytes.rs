//! Whether a buildx node's endpoint is Asagiri's, over their bytes. Buildx
//! preserves the spelling used when registering a Windows pipe, so for an
//! `npipe://` endpoint a node matches with backslashes read as slashes and
//! ASCII letters of either case; any other endpoint matches only exactly.

#[allow(clippy::manual_is_ascii_check)]
pub(super) fn same_endpoint_bytes(node: &[u8], endpoint: &[u8]) -> bool {
    if node.len() != endpoint.len() {
        return false;
    }
    let mut index = 0usize;
    while index < node.len() && node[index] == endpoint[index] {
        index += 1;
    }
    if index == node.len() {
        return true;
    }
    if endpoint.len() < 8
        || endpoint[0] != b'n'
        || endpoint[1] != b'p'
        || endpoint[2] != b'i'
        || endpoint[3] != b'p'
        || endpoint[4] != b'e'
        || endpoint[5] != b':'
        || endpoint[6] != b'/'
        || endpoint[7] != b'/'
    {
        return false;
    }
    index = 0;
    while index < node.len() {
        let slashed = if node[index] == b'\\' { b'/' } else { node[index] };
        let left = if matches!(slashed, b'A'..=b'Z') { slashed + 32 } else { slashed };
        let right = if matches!(endpoint[index], b'A'..=b'Z') { endpoint[index] + 32 } else { endpoint[index] };
        if left != right {
            return false;
        }
        index += 1;
    }
    true
}
