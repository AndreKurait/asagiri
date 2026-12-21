//! Where a tag that starts with `name` (`<script`, `</script`) is in `text`
//! from `from`, as HTML reads it: in any ASCII case, followed by a space,
//! `/` or `>` (a space being ASCII white space: tab, line feed, form feed,
//! carriage return or space). `name` is never empty.

// The prover reads a byte range, not u8::is_ascii_uppercase.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn find_tag(text: &str, name: &str, from: usize) -> Option<usize> {
    let lower = text.as_bytes();
    let want = name.as_bytes();
    let n = want.len();
    let end = lower.len().saturating_sub(n - 1);
    let mut i = from;
    while i < end {
        let mut same = true;
        let mut j = 0;
        while same && j < n {
            let (a, b) = (lower[i + j], want[j]);
            same = a == b || (matches!(a, b'A'..=b'Z') && a + 32 == b) || (matches!(b, b'A'..=b'Z') && b + 32 == a);
            j += 1;
        }
        if same && i + n < lower.len() && matches!(lower[i + n], b'\t' | b'\n' | b'\x0c' | b'\r' | b' ' | b'/' | b'>') {
            return Some(i);
        }
        i += 1;
    }
    None
}
