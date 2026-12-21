//! Each `<script>`'s text in `index` from `from` on, as HTML reads it: from
//! the `>` that ends the tag to the next `</script` tag, or to the end of
//! `index` when there is none, whatever string that is in; the search goes
//! on after it. `find` is the parent's `find_tag`. Every span starts just
//! after a `>` and ends at a `<` or at the end, so both ends are character
//! boundaries.

pub(super) fn script_spans(index: &str, from: usize, find: impl Fn(&str, &str, usize) -> Option<usize>) -> Vec<(usize, usize)> {
    let bytes = index.as_bytes();
    let mut out = Vec::new();
    let mut at = from;
    while let Some(i) = find(index, "<script", at) {
        let mut gt = i;
        while gt < bytes.len() && bytes[gt] != b'>' {
            gt += 1;
        }
        if gt == bytes.len() {
            break;
        }
        let open = gt + 1;
        let close = find(index, "</script", open).unwrap_or(bytes.len());
        out.push((open, close));
        at = close;
    }
    out
}
