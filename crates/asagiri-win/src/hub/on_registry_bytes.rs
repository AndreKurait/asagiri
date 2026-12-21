//! Whether an image name starts with a registry host, read over its bytes:
//! it has a `/`, and the text before the first `/` holds a `.` or a `:` or
//! is `localhost` (`ghcr.io/o/r`, `localhost:5000/app`, not `library/r`).

pub(super) fn on_registry_bytes(name: &[u8]) -> bool {
    let mut index = 0usize;
    let mut marked = false;
    while index < name.len() {
        let b = name[index];
        if b == b'/' {
            return marked
                || (index == 9
                    && name[0] == b'l'
                    && name[1] == b'o'
                    && name[2] == b'c'
                    && name[3] == b'a'
                    && name[4] == b'l'
                    && name[5] == b'h'
                    && name[6] == b'o'
                    && name[7] == b's'
                    && name[8] == b't');
        }
        if b == b'.' || b == b':' {
            marked = true;
        }
        index += 1;
    }
    false
}
