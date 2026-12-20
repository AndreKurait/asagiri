//! Which image a `build-path` lookup names, as its index in `ids`: what
//! `resolve_id` returns. The byte loops are `strip_prefix("sha256:")`,
//! `bytes().all(is_ascii_hexdigit)`, `starts_with` and the filter of the
//! old code written out, so the proof sees them. Proved for every input by
//! proofs/asagiri-nativebuild-resolve-index.rs.

/// The index of the one id in `ids` that `asked` is a full or short id of
/// (hex digits after an optional `sha256:`, at most 64, matched after the
/// id's own `sha256:`), else of the first id equal to `by_name`, else `None`.
/// A short id two images share names neither of them.
pub(super) fn resolve_index(asked: &str, ids: &[&str], by_name: Option<&str>) -> Option<usize> {
    let bytes = asked.as_bytes();
    let start = if bytes.len() >= 7
        && bytes[0] == b's'
        && bytes[1] == b'h'
        && bytes[2] == b'a'
        && bytes[3] == b'2'
        && bytes[4] == b'5'
        && bytes[5] == b'6'
        && bytes[6] == b':'
    {
        7
    } else {
        0
    };
    let hex = &bytes[start..bytes.len()];
    let mut hex_ok = !hex.is_empty() && hex.len() <= 64;
    let mut digit = 0;
    while hex_ok && digit < hex.len() {
        match hex[digit] {
            b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' => digit += 1,
            _ => hex_ok = false,
        }
    }
    if hex_ok {
        let mut found: Option<usize> = None;
        let mut ambiguous = false;
        let mut index = 0;
        while index < ids.len() {
            let id = ids[index].as_bytes();
            if id.len() >= 7 + hex.len()
                && id[0] == b's'
                && id[1] == b'h'
                && id[2] == b'a'
                && id[3] == b'2'
                && id[4] == b'5'
                && id[5] == b'6'
                && id[6] == b':'
                && &id[7..7 + hex.len()] == hex
            {
                if found.is_some() {
                    ambiguous = true;
                } else {
                    found = Some(index);
                }
            }
            index += 1;
        }
        if !ambiguous && found.is_some() {
            return found;
        }
    }
    if let Some(name) = by_name {
        let mut position = 0;
        while position < ids.len() {
            if ids[position] == name {
                return Some(position);
            }
            position += 1;
        }
    }
    None
}
