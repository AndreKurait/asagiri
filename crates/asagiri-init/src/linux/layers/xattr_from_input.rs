//! Whether an extended attribute named so may be set from what an image, a
//! build or a copy says: one rule for every place the agent sets them.

/// The namespace an image may never set: `trusted.` (with its dot).
const TRUSTED: [u8; 8] = [b't', b'r', b'u', b's', b't', b'e', b'd', b'.'];

/// `trusted.*` never (overlayfs reads `trusted.overlay.opaque`, `redirect`
/// and `metacopy` on these very folders, so a claimed one would change what
/// a layer shows; Docker's store holds none either). `security.*` is kept,
/// as go-archive and BuildKit keep `security.capability` (file
/// capabilities); `user.*` and the rest are kept. The byte loop is
/// `!name.starts_with(b"trusted.")` written out, so the proof sees it.
pub fn xattr_from_input(name: &[u8]) -> bool {
    if name.len() < TRUSTED.len() {
        return true;
    }
    let mut index = 0;
    while index < TRUSTED.len() {
        if name[index] != TRUSTED[index] {
            return true;
        }
        index += 1;
    }
    false
}
