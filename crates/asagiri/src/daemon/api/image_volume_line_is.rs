//! Whether a guest mount line is one for a CRI image volume, read over its
//! bytes: exactly three tab-separated fields, with `image` among the comma
//! items of the last. Fields and items are what `str::split` gives at each
//! tab and comma.

/// `image`, byte by byte.
#[allow(clippy::byte_char_slices)]
const IMAGE: [u8; 5] = [b'i', b'm', b'a', b'g', b'e'];

pub(super) fn image_volume_line_is(line: &[u8]) -> bool {
    let n = line.len();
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
    let mut start = second + 1;
    loop {
        let mut end = start;
        while end < n && line[end] != b',' {
            end += 1;
        }
        if &line[start..end] == IMAGE.as_slice() {
            return true;
        }
        if end == n {
            return false;
        }
        start = end + 1;
    }
}
