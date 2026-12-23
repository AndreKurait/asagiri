//! One counter of a cgroup's flat keyed file (`memory.stat`, `cpu.stat`,
//! `memory.events`: `oom_kill 3`), read as `str::lines`, `find_map` with
//! `strip_prefix(key)` and `strip_prefix(' ')`, `str::trim` and
//! `str::parse::<u64>` (`trim` and `parse`) read it: the first line that
//! starts with `key` and a space holds the value, so `kernel_stack 4` is not
//! the line of `kernel`; None when that value does not read (a later line of
//! the key is not tried) or no line has the key.

pub(super) fn keyed_value(text: &[u8], key: &[u8], trim: impl Fn(&[u8]) -> &[u8], parse: impl Fn(&[u8]) -> Option<u64>) -> Option<u64> {
    let mut line = 0usize;
    while line < text.len() {
        let mut end = line;
        while end < text.len() && text[end] != b'\n' {
            end += 1;
        }
        // A line's `\r` before its `\n`, which `str::lines` drops, cannot end
        // the key and its space, and is white space that `trim` drops too.
        let words = &text[line..end];
        if words.len() > key.len() && &words[..key.len()] == key && words[key.len()] == b' ' {
            return parse(trim(&words[key.len() + 1..]));
        }
        // Past the line's `\n`, or at the end of the text.
        line = if end < text.len() { end + 1 } else { end };
    }
    None
}
