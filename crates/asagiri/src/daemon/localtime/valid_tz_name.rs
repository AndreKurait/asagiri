//! The check that keeps a `TZ` zone name a relative path below
//! `/usr/share/zoneinfo`.

/// Strict validation for relative IANA zone names from `TZ` (e.g.
/// `"Asia/Shanghai"`, `"America/New_York"`, `"Etc/GMT+5"`): 1 to 255 bytes of
/// ASCII `[A-Za-z0-9_+.-/]` whose `/`-separated components are non-empty and
/// neither `.` nor `..`, so no leading, trailing or doubled `/`, and no `\`
/// or `\0`.
pub fn valid_tz_name(tz: &str) -> bool {
    let bytes = tz.as_bytes();
    if bytes.is_empty() || bytes.len() > 255 {
        return false;
    }
    // The current component starts at `start`; the end of the name ends the last one.
    let mut start = 0usize;
    let mut index = 0usize;
    while index <= bytes.len() {
        if index == bytes.len() || bytes[index] == b'/' {
            let n = index - start;
            if n == 0 || (n <= 2 && bytes[start] == b'.' && bytes[index - 1] == b'.') {
                return false;
            }
            start = index + 1;
        } else if !matches!(bytes[index], b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'+' | b'-' | b'.') {
            return false;
        }
        index += 1;
    }
    true
}
