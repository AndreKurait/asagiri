//! Whether the part of a bundle identifier after `dev.asagiri.app.` names a
//! feature app: non-empty and made only of `a`-`z` and `0`-`9`, so every
//! name derived from it (`~/.asagiri-<f>`, `asagiri-<f>`,
//! `dev.asagiri.daemon.<f>`) stays one path component and `featured` can
//! slice its first byte. Proved for every input by
//! proofs/asagiri-flavor-is-feature-id.rs.

pub(super) fn is_feature_id(f: &[u8]) -> bool {
    if f.is_empty() {
        return false;
    }
    let mut index = 0;
    while index < f.len() {
        if !matches!(f[index], b'a'..=b'z' | b'0'..=b'9') {
            return false;
        }
        index += 1;
    }
    true
}
