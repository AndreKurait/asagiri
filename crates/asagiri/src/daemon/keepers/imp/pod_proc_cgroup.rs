//! Whether a `procs/` entry's cgroup is a direct child of the pod's cgroup
//! parent named like a pod's own cgroup (keepers.rs
//! `is_valid_pod_proc_cgroup`, design.md K6): `rel` is the parent's
//! `cgroup_rel` and `leaf` its `pod_cgroup_leaf`. A sibling pod, the parent
//! itself, a nested cgroup, a `.` or `..` segment or another name is refused.

pub(super) fn pod_proc_cgroup(cg: &[u8], parent: &[u8], rel: impl Fn(&[u8]) -> (usize, usize), leaf: impl Fn(&[u8], usize, usize) -> bool) -> bool {
    if cg.is_empty() {
        return false;
    }
    let mut index = 0usize;
    while index < cg.len() {
        if cg[index] < 0x20 || cg[index] == 0x7f {
            // A control byte or DEL.
            return false;
        }
        index += 1;
    }
    // The parent without its trailing `/` must be absolute and hold no `..`
    // (once trimmed it can no longer be `/` itself).
    let mut p_len = parent.len();
    while p_len > 0 && parent[p_len - 1] == b'/' {
        p_len -= 1;
    }
    if p_len == 0 || parent[0] != b'/' {
        // Empty or relative.
        return false;
    }
    let mut dot = 1usize;
    while dot < p_len {
        if parent[dot - 1] == b'.' && parent[dot] == b'.' {
            // A `..` in the parent.
            return false;
        }
        dot += 1;
    }
    // Below the cgroup2 mount, no segment is `.` or `..`. Pure cgroup v2
    // only: a hybrid tree's `/sys/fs/cgroup/unified` is not a pod cgroup.
    let (start, end) = rel(cg);
    let mut seg = start;
    while seg < end {
        if (seg == start || cg[seg - 1] == b'/')
            && cg[seg] == b'.'
            && (seg + 1 == end || cg[seg + 1] == b'/' || (cg[seg + 1] == b'.' && (seg + 2 == end || cg[seg + 2] == b'/')))
        {
            // A `.` or `..` segment.
            return false;
        }
        seg += 1;
    }
    // Then the parent, one `/` and one nonempty name with no `/` in it.
    if end - start <= p_len || end - start - p_len < 2 {
        // Too short for the parent, a `/` and a name.
        return false;
    }
    let mut k = 0usize;
    while k < p_len {
        if cg[start + k] != parent[k] {
            // Not below the parent.
            return false;
        }
        k += 1;
    }
    if cg[start + p_len] != b'/' {
        // The parent's name goes on.
        return false;
    }
    let mut tail = start + p_len + 1;
    while tail < end {
        if cg[tail] == b'/' {
            // A nested cgroup.
            return false;
        }
        tail += 1;
    }
    leaf(cg, start + p_len + 1, end)
}
