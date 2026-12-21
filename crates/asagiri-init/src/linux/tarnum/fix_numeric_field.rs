//! Mends the numeric field `h[a..b]` of a tar header as Go reads it, for
//! tar-rs: a field of only NULs and spaces is 0 (`b - a - 1` zeros and a
//! NUL), and a leading run of NULs and spaces that holds a NUL becomes zeros
//! (Go's parseOctal trims " \x00"; tar-rs would stop at the first NUL).
//! Whether it changed anything. Callers pass a field with `a < b <= 512`.

pub(super) fn fix_numeric_field(h: &mut [u8; 512], a: usize, b: usize) -> bool {
    let mut lead = 0;
    let mut nul = false;
    while a + lead < b && (h[a + lead] == 0 || h[a + lead] == b' ') {
        if h[a + lead] == 0 {
            nul = true;
        }
        lead += 1;
    }
    if lead == b - a {
        let mut i = a;
        while i < b - 1 {
            h[i] = b'0';
            i += 1;
        }
        h[b - 1] = 0;
        true
    } else if nul {
        let mut i = a;
        while i < a + lead {
            h[i] = b'0';
            i += 1;
        }
        true
    } else {
        false
    }
}
