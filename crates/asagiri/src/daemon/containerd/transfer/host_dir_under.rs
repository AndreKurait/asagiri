//! Whether `dir` names `root` or a path below it, read as std's `Path`
//! reads two paths on Unix (`is_absolute`, `components`, `starts_with`):
//! `dir` must be absolute and hold no `..` component, `root` must be
//! absolute (or empty), and each of `root`'s components (its `/`-separated
//! parts that are neither empty nor `.`) must equal the next one of
//! `dir`'s, so `/a/bc` is not below `/a/b`.

pub(super) fn host_dir_under(dir: &[u8], root: &[u8]) -> bool {
    if dir.is_empty() || dir[0] != b'/' || (!root.is_empty() && root[0] != b'/') {
        return false;
    }
    // No component of `dir` may be `..`.
    let mut seg = 0usize;
    let mut i = 0usize;
    while i <= dir.len() {
        if i == dir.len() || dir[i] == b'/' {
            if i - seg == 2 && dir[seg] == b'.' && dir[seg + 1] == b'.' {
                return false;
            }
            seg = i + 1;
        }
        i += 1;
    }
    // Each component of `root` must be the next one of `dir`.
    let mut d = 0usize;
    let mut rs = 0usize;
    let mut r = 0usize;
    while r <= root.len() {
        if r == root.len() || root[r] == b'/' {
            if r - rs > 1 || (r - rs == 1 && root[rs] != b'.') {
                let mut ds = d;
                let mut de = d;
                loop {
                    if de > dir.len() {
                        return false;
                    }
                    if de == dir.len() || dir[de] == b'/' {
                        if de - ds > 1 || (de - ds == 1 && dir[ds] != b'.') {
                            break;
                        }
                        ds = de + 1;
                    }
                    de += 1;
                }
                let dpart = &dir[ds..de];
                let rpart = &root[rs..r];
                if dpart != rpart {
                    return false;
                }
                d = de + 1;
            }
            rs = r + 1;
        }
        r += 1;
    }
    true
}
