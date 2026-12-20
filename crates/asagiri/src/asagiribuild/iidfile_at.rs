//! Where a build's own `--iidfile` value is in its arguments. Proved for
//! every argument list by proofs/asagiri-asagiribuild-iidfile-at.rs.

/// `(i, 10)` for a first `--iidfile=<value>` in `args[i]` (the value
/// starts at byte 10), `(i, 0)` for the argument after a first bare
/// `--iidfile`; None when there is neither, or a bare one is last. The
/// first of either form counts.
pub(super) fn iidfile_at(args: &[String]) -> Option<(usize, usize)> {
    let flag = "--iidfile=".as_bytes();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let bytes = a.as_bytes();
        let mut joined = bytes.len() >= flag.len();
        let mut k = 0;
        while joined && k < flag.len() {
            joined = bytes[k] == flag[k];
            k += 1;
        }
        if joined {
            return Some((i, flag.len()));
        }
        if a == "--iidfile" {
            if i + 1 < args.len() {
                return Some((i + 1, 0));
            }
            return None;
        }
        i += 1;
    }
    None
}
