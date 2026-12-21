//! One field of /proc/meminfo (`MemTotal:       24656160 kB`), read as
//! `str::lines`, `find_map` with `strip_prefix`, `str::trim`,
//! `trim_end_matches("kB")` and `str::parse::<u64>` (`trim` and `parse`) read
//! it: the first line that starts with `key` (a key without `\r` or `\n`)
//! holds the value, and None when it does not read or no line has the key.

pub(super) fn meminfo_field(s: &[u8], key: &[u8], trim: impl Fn(&[u8]) -> &[u8], parse: impl Fn(&[u8]) -> Option<u64>) -> Option<u64> {
    let mut line = 0usize;
    while line < s.len() {
        let mut end = line;
        while end < s.len() && s[end] != b'\n' {
            end += 1;
        }
        // A line's `\r` before its `\n`, which `str::lines` drops, is white
        // space that `trim` drops too.
        let text = &s[line..end];
        if text.len() >= key.len() && &text[..key.len()] == key {
            let mut value = trim(&text[key.len()..]);
            // Every `kB` at the end, as `trim_end_matches("kB")` removes them.
            while value.len() >= 2 && value[value.len() - 2] == b'k' && value[value.len() - 1] == b'B' {
                value = &value[..value.len() - 2];
            }
            return parse(trim(value));
        }
        // Past the line's `\n`, or at the end of the text.
        line = if end < s.len() { end + 1 } else { end };
    }
    None
}
