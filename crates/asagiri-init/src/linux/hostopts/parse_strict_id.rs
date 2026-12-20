//! Strict Linux UID/GID parser for `/etc/passwd` and `/etc/group` columns
//! (and the ids of `--group-add` and user-namespace lines): ASCII digits
//! only (leading zeroes allowed, no sign, no space), and a value strictly
//! below `u32::MAX`, which the kernel keeps for "no id" (rejects `+0`, `-1`,
//! `4294967295`). Read over the bytes so the proof sees every step.

pub(crate) fn parse_strict_id(s: &str) -> Option<u32> {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut index = 0;
    let mut value = 0u64;
    while index < bytes.len() {
        let digit = match bytes[index] {
            b'0'..=b'9' => bytes[index] - b'0',
            // A non-digit anywhere refuses the id.
            _ => return None,
        };
        value = value * 10 + digit as u64;
        if value >= u32::MAX as u64 {
            // More digits cannot bring the value back under u32::MAX.
            return None;
        }
        index += 1;
    }
    Some(value as u32)
}
