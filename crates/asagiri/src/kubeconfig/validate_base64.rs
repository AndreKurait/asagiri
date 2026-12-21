//! Inline certificate and key data from k3s's kubeconfig: non-empty standard
//! base64 (`A-Z a-z 0-9 + /`) in whole quanta of four, at most two `=` of
//! padding at the end only, and canonical padding bits (the bits a padded
//! quantum drops must be zero, so a mutated last character cannot slip by).
//! Read over the bytes so the proof can see every step.

// The prover needs the remainder, not usize::is_multiple_of.
#[allow(clippy::manual_is_multiple_of)]
pub(super) fn validate_base64(s: &str) -> Result<(), &'static str> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return Err("must be non-empty standard base64");
    }
    let mut eq_pos = 0;
    while eq_pos < bytes.len() && bytes[eq_pos] != b'=' {
        eq_pos += 1;
    }
    // At most two `=`, and everything from the first `=` on must be `=`.
    if bytes.len() - eq_pos > 2 {
        return Err("invalid base64 padding");
    }
    let mut index = eq_pos;
    while index < bytes.len() {
        if bytes[index] != b'=' {
            return Err("invalid base64 padding");
        }
        index += 1;
    }
    // Every byte before it a base64 digit; `last` is the value of the final one.
    let mut last = 0;
    let mut index = 0;
    while index < eq_pos {
        let b = bytes[index];
        last = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err("invalid base64 character"),
        };
        index += 1;
    }
    // Check canonical zero padding bits on trailing quantum so mutated padding cannot slip by.
    let pad = bytes.len() - eq_pos;
    if (pad == 1 && last & 0b0011 != 0) || (pad == 2 && last & 0b1111 != 0) {
        return Err("non-canonical base64 padding bits");
    }
    Ok(())
}
