//! Whether a host is one a plugin's `sites` entry allows: the exact name, or
//! for `*.domain.tld` any name that ends in `.domain.tld` with at least one
//! byte before that dot (the bare `domain.tld` is not matched).

/// Checks if `host` matches an allowlisted site entry (exact match or `*.domain.tld`).
pub fn site_matches(pattern: &str, host: &str) -> bool {
    let pat = pattern.as_bytes();
    let name = host.as_bytes();
    if pat.len() < 2 || pat[0] != b'*' || pat[1] != b'.' {
        return pattern == host;
    }
    let suffix_len = pat.len() - 2;
    if name.len() <= suffix_len + 1 {
        return false;
    }
    let start = name.len() - suffix_len;
    if name[start - 1] != b'.' {
        return false;
    }
    let mut index = 0;
    while index < suffix_len {
        if name[start + index] != pat[2 + index] {
            return false;
        }
        index += 1;
    }
    true
}
