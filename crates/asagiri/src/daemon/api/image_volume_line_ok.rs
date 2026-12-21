//! Whether a guest mount line for a CRI image volume is what the CRI service
//! writes and nothing more, read over its bytes: no LF, CR or NUL; exactly
//! three tab-separated fields; the first a comma list of layer digests
//! (`sha256:` and 64 lowercase hex digits); the second an absolute target
//! with no `..` component; the third a comma list of flags drawn from
//! `image`, `ro` and `sub=<path>` (the path nonempty, relative, with no `..`
//! component), with `ro` among them. Fields, list items and path components
//! are what `str::split` gives at each tab, comma and `/`.

/// `sha256:`, byte by byte.
#[allow(clippy::byte_char_slices)]
const SHA256: [u8; 7] = [b's', b'h', b'a', b'2', b'5', b'6', b':'];
/// `ro`, byte by byte.
#[allow(clippy::byte_char_slices)]
const RO: [u8; 2] = [b'r', b'o'];
/// `image`, byte by byte.
#[allow(clippy::byte_char_slices)]
const IMAGE: [u8; 5] = [b'i', b'm', b'a', b'g', b'e'];
/// `sub=`, byte by byte.
#[allow(clippy::byte_char_slices)]
const SUB: [u8; 4] = [b's', b'u', b'b', b'='];

pub(super) fn image_volume_line_ok(line: &[u8]) -> bool {
    let n = line.len();
    let mut i = 0usize;
    while i < n {
        if line[i] == b'\n' || line[i] == b'\r' || line[i] == 0 {
            return false;
        }
        i += 1;
    }
    // The fields end at the first and second tab; there is no third.
    let mut first = 0usize;
    while first < n && line[first] != b'\t' {
        first += 1;
    }
    if first == n {
        return false;
    }
    let mut second = first + 1;
    while second < n && line[second] != b'\t' {
        second += 1;
    }
    if second == n {
        return false;
    }
    let mut third = second + 1;
    while third < n && line[third] != b'\t' {
        third += 1;
    }
    if third != n {
        return false;
    }
    // Layers: every item `sha256:` and 64 lowercase hex digits.
    let mut start = 0usize;
    loop {
        let mut end = start;
        while end < first && line[end] != b',' {
            let at = end - start;
            if at < SHA256.len() {
                if line[end] != SHA256[at] {
                    return false;
                }
            } else if !matches!(line[end], b'0'..=b'9' | b'a'..=b'f') {
                return false;
            }
            end += 1;
        }
        if end - start != SHA256.len() + 64 {
            return false;
        }
        if end == first {
            break;
        }
        start = end + 1;
    }
    // Target: absolute, and no `..` component.
    if second == first + 1 || line[first + 1] != b'/' {
        return false;
    }
    let mut k = first + 1;
    while k + 1 < second {
        if line[k] == b'.' && line[k + 1] == b'.' && (k == first + 1 || line[k - 1] == b'/') && (k + 2 == second || line[k + 2] == b'/') {
            return false;
        }
        k += 1;
    }
    // Flags: image, ro and sub=<relative path>, with ro among them.
    let mut ro = false;
    let mut start = second + 1;
    loop {
        let mut end = start;
        while end < n && line[end] != b',' {
            end += 1;
        }
        let w = &line[start..end];
        if w == RO.as_slice() {
            ro = true;
        } else if w != IMAGE.as_slice() {
            if w.len() <= SUB.len() || &w[0..SUB.len()] != SUB.as_slice() || w[SUB.len()] == b'/' {
                return false;
            }
            let mut k = start + SUB.len();
            while k + 1 < end {
                if line[k] == b'.' && line[k + 1] == b'.' && (k == start + SUB.len() || line[k - 1] == b'/') && (k + 2 == end || line[k + 2] == b'/') {
                    return false;
                }
                k += 1;
            }
        }
        if end == n {
            break;
        }
        start = end + 1;
    }
    ro
}
