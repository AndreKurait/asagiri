//! The bytes of a Dockerfile path in the build context: its parts between
//! `/` and `\` separators, without empty and `.` parts, joined with `/`
//! (`./a//b/` is `a/b`); `None` when a part is `..`, which could leave
//! the context. Only whole parts and `/` bytes are copied, so UTF-8 text
//! stays UTF-8.

pub(super) fn clean_path_bytes(p: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut index = 0;
    loop {
        if index == p.len() || p[index] == b'/' || p[index] == b'\\' {
            let len = index - start;
            if len == 2 && p[start] == b'.' && p[start + 1] == b'.' {
                return None;
            }
            if len > 0 && !(len == 1 && p[start] == b'.') {
                if !out.is_empty() {
                    out.push(b'/');
                }
                let mut copied = start;
                while copied < index {
                    out.push(p[copied]);
                    copied += 1;
                }
            }
            if index == p.len() {
                return Some(out);
            }
            start = index + 1;
        }
        index += 1;
    }
}
