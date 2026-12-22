//! Whether a mountpoint covers a path, on their bytes: with trailing slashes
//! dropped (a path of slashes only is `/`), the mountpoint is `/`, equals the
//! path, or is a prefix of it followed by a `/`. So `/var/lib` covers
//! `/var/lib/x` and `/var/lib/`, not `/var/library`.

pub(super) fn mount_covers_bytes(mp: &[u8], target: &[u8]) -> bool {
    let mut m = mp.len();
    while m > 0 && mp[m - 1] == b'/' {
        m -= 1;
    }
    // `/` covers every path.
    if m == 0 {
        return true;
    }
    let mut t = target.len();
    while t > 0 && target[t - 1] == b'/' {
        t -= 1;
    }
    // A target of slashes only is `/`, which no other mountpoint covers.
    if t < m {
        return false;
    }
    let mut i = 0;
    while i < m {
        if mp[i] != target[i] {
            return false;
        }
        i += 1;
    }
    t == m || target[m] == b'/'
}
