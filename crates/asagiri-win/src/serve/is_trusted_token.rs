//! Whether an opened process token belongs to this user, SYSTEM, or
//! elevated Administrators at Medium integrity or above. Proved for every
//! token by proofs/win-serve-is-trusted-token.rs.

/// The Medium integrity level's RID: anything below it is never trusted.
pub(super) const SECURITY_MANDATORY_MEDIUM_RID: u32 = 0x0000_2000;

/// SIDs are compared as `str::eq_ignore_ascii_case` does, byte by byte:
/// the user with `current_user_sid`, the user with SYSTEM (`S-1-5-18`), the
/// owner with Administrators (`S-1-5-32-544`; only their `S` has a case).
// The prover has no u8::is_ascii_uppercase, so the byte range is spelled out.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn is_trusted_token(user_sid: &str, owner_sid: Option<&str>, integrity_rid: u32, current_user_sid: Option<&str>) -> bool {
    if integrity_rid < SECURITY_MANDATORY_MEDIUM_RID {
        return false;
    }
    let user = user_sid.as_bytes();
    if let Some(me) = current_user_sid {
        let me = me.as_bytes();
        if user.len() == me.len() {
            let mut same = true;
            let mut i = 0;
            while i < user.len() {
                let a = if matches!(user[i], b'A'..=b'Z') { user[i] + 32 } else { user[i] };
                let b = if matches!(me[i], b'A'..=b'Z') { me[i] + 32 } else { me[i] };
                if a != b {
                    same = false;
                }
                i += 1;
            }
            if same {
                return true;
            }
        }
    }
    let system = user.len() == 8
        && (user[0] == b'S' || user[0] == b's')
        && user[1] == b'-'
        && user[2] == b'1'
        && user[3] == b'-'
        && user[4] == b'5'
        && user[5] == b'-'
        && user[6] == b'1'
        && user[7] == b'8';
    let admins = match owner_sid {
        Some(owner) => {
            let o = owner.as_bytes();
            o.len() == 12
                && (o[0] == b'S' || o[0] == b's')
                && o[1] == b'-'
                && o[2] == b'1'
                && o[3] == b'-'
                && o[4] == b'5'
                && o[5] == b'-'
                && o[6] == b'3'
                && o[7] == b'2'
                && o[8] == b'-'
                && o[9] == b'5'
                && o[10] == b'4'
                && o[11] == b'4'
        }
        None => false,
    };
    system || admins
}
