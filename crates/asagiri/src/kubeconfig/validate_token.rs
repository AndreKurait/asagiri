//! A bearer token from k3s's kubeconfig: 1..=8192 bytes, a non-empty run of
//! ASCII letters, digits and `.` `_` `~` `+` `/` `-`, then only `=` padding.
//! So it is one YAML plain scalar: no whitespace, quote, `#`, `:` or newline.
//! Read over the bytes so the proof can see every step.

pub(super) fn validate_token(s: &str) -> Result<(), &'static str> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes.len() > 8192 {
        return Err("must be non-empty and <= 8192 bytes");
    }
    let mut eq_pos = 0;
    while eq_pos < bytes.len() && bytes[eq_pos] != b'=' {
        eq_pos += 1;
    }
    // Everything from the first `=` on must be `=`.
    let mut index = eq_pos;
    while index < bytes.len() {
        if bytes[index] != b'=' {
            return Err("invalid trailing `=` padding in token");
        }
        index += 1;
    }
    if eq_pos == 0 {
        return Err("invalid trailing `=` padding in token");
    }
    // And every byte before it a token byte.
    let mut index = 0;
    while index < eq_pos {
        if !matches!(bytes[index], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'.' | b'_' | b'~' | b'+' | b'/' | b'-') {
            return Err("invalid character in token");
        }
        index += 1;
    }
    Ok(())
}
