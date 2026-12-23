//! Where the credentials sit in an `Authorization: Basic` value: after spaces
//! or tabs, the scheme `basic` in any ASCII case, at least one space or tab,
//! then the payload up to the trailing spaces or tabs. Returns the payload's
//! start and end, or none for any other scheme or shape.
//! proofs/asagiri-share-basic-auth-payload.rs verifies this exact function
//! with Verus.

pub(super) fn basic_auth_payload(h: &[u8]) -> Option<(usize, usize)> {
    let mut start = 0;
    while start < h.len() && (h[start] == b' ' || h[start] == b'\t') {
        start += 1;
    }
    let mut end = h.len();
    while end > start && (h[end - 1] == b' ' || h[end - 1] == b'\t') {
        end -= 1;
    }
    // The scheme runs to the first space or tab.
    let mut split = start;
    while split < end && h[split] != b' ' && h[split] != b'\t' {
        split += 1;
    }
    if split == end || split - start != 5 {
        return None;
    }
    if !(matches!(h[start], b'B' | b'b')
        && matches!(h[start + 1], b'A' | b'a')
        && matches!(h[start + 2], b'S' | b's')
        && matches!(h[start + 3], b'I' | b'i')
        && matches!(h[start + 4], b'C' | b'c'))
    {
        return None;
    }
    let mut from = split;
    while from < end && (h[from] == b' ' || h[from] == b'\t') {
        from += 1;
    }
    Some((from, end))
}
