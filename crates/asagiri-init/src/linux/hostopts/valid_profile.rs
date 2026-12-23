//! A profile name the kernel can be asked for: printable, no spaces (the
//! request is `exec <name>`), not empty, at most 255 bytes. Proved for every
//! string by proofs/init-hostopts-valid-profile.rs.

pub(super) fn valid_profile(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 255 {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        // `is_ascii_graphic`: `!` through `~`.
        if !matches!(bytes[index], 0x21..=0x7e) {
            return false;
        }
        index += 1;
    }
    true
}
