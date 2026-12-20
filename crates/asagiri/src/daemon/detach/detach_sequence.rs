//! The bytes of a `--detach-keys` value: comma-separated keys, each a single
//! ASCII character or `ctrl-` and one of `a`-`z`, `@`, `[`, `\`, `]`, `^`,
//! `_`, as Docker reads them; any other key refuses the whole value.

pub(super) fn detach_sequence(value: &[u8]) -> Option<Vec<u8>> {
    let mut sequence = Vec::new();
    if value.is_empty() {
        return Some(sequence);
    }
    let mut start = 0;
    let mut i = 0;
    loop {
        let at_end = i == value.len();
        if at_end || value[i] == b',' {
            let byte = if i - start == 1 {
                value[start]
            } else if i - start == 6
                && value[start] == b'c'
                && value[start + 1] == b't'
                && value[start + 2] == b'r'
                && value[start + 3] == b'l'
                && value[start + 4] == b'-'
            {
                match value[start + 5] {
                    b'a'..=b'z' => value[start + 5] - b'a' + 1,
                    b'@' => 0,
                    b'[' => 27,
                    b'\\' => 28,
                    b']' => 29,
                    b'^' => 30,
                    b'_' => 31,
                    _ => return None,
                }
            } else {
                return None;
            };
            if byte >= 0x80 {
                return None;
            }
            // One key read.
            sequence.push(byte);
            if at_end {
                return Some(sequence);
            }
            start = i + 1;
        }
        i += 1;
    }
}
