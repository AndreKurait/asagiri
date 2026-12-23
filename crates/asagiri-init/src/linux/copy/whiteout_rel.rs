//! The layer tar name that deletes `rel`: an overlay whiteout, `.wh.` put
//! in front of its last path component, its parent directories kept as they
//! are. Proved for every name by proofs/init-copy-whiteout-rel.rs.

/// What a whiteout's name starts with.
#[allow(clippy::byte_char_slices)]
const WHITEOUT: [u8; 4] = [b'.', b'w', b'h', b'.'];

pub(super) fn whiteout_rel(rel: &[u8]) -> Vec<u8> {
    // Just after the last `/`, as `rposition` finds it, or 0 when there is none.
    let mut split = rel.len();
    while split > 0 && rel[split - 1] != b'/' {
        split -= 1;
    }
    let mut out = Vec::new();
    out.extend_from_slice(&rel[..split]);
    out.extend_from_slice(&WHITEOUT);
    out.extend_from_slice(&rel[split..]);
    out
}
