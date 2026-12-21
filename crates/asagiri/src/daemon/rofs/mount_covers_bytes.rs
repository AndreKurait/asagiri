//! Whether a mount at `mp` covers the path `target`, both compared without
//! their trailing slashes (a path of slashes only is `/`): the root covers
//! everything, and any other mount point covers itself and the paths below
//! it (`/var/lib/asagiri` covers `/var/lib/asagiri/x`, not
//! `/var/lib/asagiri2`).

pub(super) fn mount_covers_bytes(mp: &[u8], target: &[u8]) -> bool {
    let mut m = mp.len();
    while m > 0 && mp[m - 1] == b'/' {
        m -= 1;
    }
    let mut t = target.len();
    while t > 0 && target[t - 1] == b'/' {
        t -= 1;
    }
    if m == 0 {
        return true;
    }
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
