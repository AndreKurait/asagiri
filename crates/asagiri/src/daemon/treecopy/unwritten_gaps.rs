//! The gaps `finish_sparse` punches as holes in a sparse copy: before,
//! between and after the written ranges, as (offset, length). Proved for
//! every input by proofs/asagiri-treecopy-unwritten-gaps.rs: for sorted
//! ranges inside the file they are exactly the unwritten bytes.

pub(super) fn unwritten_gaps(len: u64, written: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let mut gaps: Vec<(u64, u64)> = Vec::new();
    let mut cursor = 0u64;
    let mut i = 0;
    while i < written.len() {
        let (start, end) = written[i];
        if start > cursor {
            gaps.push((cursor, start - cursor));
        }
        cursor = cursor.max(end);
        i += 1;
    }
    if len > cursor {
        gaps.push((cursor, len - cursor));
    }
    gaps
}
