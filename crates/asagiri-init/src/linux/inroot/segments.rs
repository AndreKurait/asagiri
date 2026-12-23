//! The names a Unix path is made of, as byte ranges, in order: the runs
//! between `/` separators that are not empty and not `.`. The leading `/`,
//! repeated and trailing slashes, and `.` produce nothing; `..` is kept as
//! it is (the walk resolves it against the root). This is what
//! `Path::components` yields as `Normal` and `ParentDir` on Unix.

pub(super) fn segments(path: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut index = 0;
    loop {
        if index == path.len() || path[index] == b'/' {
            // A name ends here: kept unless it is empty or `.`.
            if index > start && (index != start + 1 || path[start] != b'.') {
                out.push((start, index));
            }
            // Every name up to `index` is in `out` now.
            if index == path.len() {
                return out;
            }
            start = index + 1;
        }
        index += 1;
    }
}
