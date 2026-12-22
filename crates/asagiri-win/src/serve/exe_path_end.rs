//! Where an unquoted service command line's program ends, over its bytes:
//! just after the first `.exe` (in any ASCII case) that ends the text or is
//! followed by ASCII whitespace, so `C:\Program Files\x.exe --flag` gives
//! the whole path with its space. None when there is no such `.exe`.

pub(super) fn exe_path_end(s: &[u8]) -> Option<usize> {
    let mut i = 0usize;
    while s.len() - i >= 4 {
        if s[i] == b'.'
            && matches!(s[i + 1], b'e' | b'E')
            && matches!(s[i + 2], b'x' | b'X')
            && matches!(s[i + 3], b'e' | b'E')
            && (s.len() - i == 4 || matches!(s[i + 4], b' ' | b'\t' | b'\n' | b'\x0C' | b'\r'))
        {
            return Some(i + 4);
        }
        i += 1;
    }
    None
}
