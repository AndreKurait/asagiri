//! Whether a WTS entry's owner SID and session belong to SYSTEM in
//! Session 0. Proved for every SID and session by
//! proofs/win-serve-is-trusted-wts-owner.rs.

/// The SID is compared with `S-1-5-18` as `str::eq_ignore_ascii_case`
/// does, byte by byte (only its `S` has a case).
pub(super) fn is_trusted_wts_owner(user_sid: &str, session_id: u32) -> bool {
    let s = user_sid.as_bytes();
    let system = s.len() == 8
        && (s[0] == b'S' || s[0] == b's')
        && s[1] == b'-'
        && s[2] == b'1'
        && s[3] == b'-'
        && s[4] == b'5'
        && s[5] == b'-'
        && s[6] == b'1'
        && s[7] == b'8';
    system && session_id == 0
}
