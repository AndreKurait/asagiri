//! The word an environment switch is set to: `on`, `1`, `true` or `yes`
//! turns it on and `off`, `0`, `false` or `no` turns it off, letters in
//! either ASCII case (as `eq_ignore_ascii_case`); any other value is neither.
//! A letter is compared with `| 0x20`, which maps exactly the ASCII capital
//! of a lowercase letter onto it; digits are compared as they are.

pub(super) fn switch_word(v: &[u8]) -> Option<bool> {
    match v.len() {
        1 if v[0] == b'1' => Some(true),
        1 if v[0] == b'0' => Some(false),
        2 if (v[0] | 0x20) == b'o' && (v[1] | 0x20) == b'n' => Some(true),
        2 if (v[0] | 0x20) == b'n' && (v[1] | 0x20) == b'o' => Some(false),
        3 if (v[0] | 0x20) == b'y' && (v[1] | 0x20) == b'e' && (v[2] | 0x20) == b's' => Some(true),
        3 if (v[0] | 0x20) == b'o' && (v[1] | 0x20) == b'f' && (v[2] | 0x20) == b'f' => Some(false),
        4 if (v[0] | 0x20) == b't' && (v[1] | 0x20) == b'r' && (v[2] | 0x20) == b'u' && (v[3] | 0x20) == b'e' => Some(true),
        5 if (v[0] | 0x20) == b'f' && (v[1] | 0x20) == b'a' && (v[2] | 0x20) == b'l' && (v[3] | 0x20) == b's' && (v[4] | 0x20) == b'e' => Some(false),
        _ => None,
    }
}
