//! Where a normalized cgroup v2 path sits in `raw`, read over its bytes:
//! after one leading `/sys/fs/cgroup` that ends there or before a `/`, and
//! before any trailing `/`s. Refused when a byte is a control byte (below
//! 0x20, or 0x7f), when what is left is not a `/` followed by more, or when
//! a `/`-separated segment after that first `/` is empty, `.` or `..`.

pub(super) fn normalize_cgroup_bounds(raw: &[u8]) -> Option<(usize, usize)> {
    let n = raw.len();
    let mut index = 0usize;
    while index < n {
        if raw[index] < 0x20 || raw[index] == 0x7f {
            return None;
        }
        index += 1;
    }
    let start = if n >= 14
        && raw[0] == b'/'
        && raw[1] == b's'
        && raw[2] == b'y'
        && raw[3] == b's'
        && raw[4] == b'/'
        && raw[5] == b'f'
        && raw[6] == b's'
        && raw[7] == b'/'
        && raw[8] == b'c'
        && raw[9] == b'g'
        && raw[10] == b'r'
        && raw[11] == b'o'
        && raw[12] == b'u'
        && raw[13] == b'p'
        && (n == 14 || raw[14] == b'/')
    {
        14
    } else {
        0
    };
    let mut end = n;
    while end > start && raw[end - 1] == b'/' {
        end -= 1;
    }
    if end - start <= 1 || raw[start] != b'/' {
        return None;
    }
    let mut seg = start + 1;
    let mut i = start + 1;
    while i <= end {
        if i == end || raw[i] == b'/' {
            let len = i - seg;
            if len == 0 || (len == 1 && raw[seg] == b'.') || (len == 2 && raw[seg] == b'.' && raw[seg + 1] == b'.') {
                return None;
            }
            seg = i + 1;
        }
        i += 1;
    }
    Some((start, end))
}
