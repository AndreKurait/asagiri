//! Whether a pod metadata value may go into `CNI_ARGS` (design.md Q4): it
//! may not hold `;` or `=`, which would end the value or start another
//! pair, nor NUL, CR or LF. Read over the UTF-8 bytes, which hold one of
//! these ASCII bytes exactly where the text holds the character.

pub(super) fn cni_arg_value_ok(v: &[u8]) -> bool {
    let mut index = 0usize;
    while index < v.len() {
        let b = v[index];
        if b == b';' || b == b'=' || b == 0 || b == b'\r' || b == b'\n' {
            return false;
        }
        index += 1;
    }
    true
}
