//! Where the lines of a request or response head (without its final blank
//! line) sit: nonempty lines joined by CR LF, with no other CR or LF anywhere.
//! Returns each line's start and end, in order, or none for an empty head, an
//! empty line, a bare CR or a bare LF. proofs/asagiri-share-crlf-line-spans.rs
//! verifies this exact function with Verus.

pub(super) fn crlf_line_spans(head: &[u8]) -> Option<Vec<(usize, usize)>> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < head.len() {
        if head[i] == b'\r' {
            // A line ends only at CR LF, and is never empty.
            if i == start || i + 1 >= head.len() || head[i + 1] != b'\n' {
                return None;
            }
            out.push((start, i));
            start = i + 2;
            i += 2;
        } else if head[i] == b'\n' {
            // A bare LF.
            return None;
        } else {
            i += 1;
        }
    }
    if start == head.len() {
        return None;
    }
    out.push((start, head.len()));
    Some(out)
}
