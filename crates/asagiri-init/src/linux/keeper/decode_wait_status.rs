//! The exit code a keeper records for a reaped child's wait status: the
//! child's exit status when it exited, 128 plus the signal number when a
//! signal killed it, and 255 for any other status (stopped or continued).
//! The tests are Linux's `WIFEXITED`, `WEXITSTATUS`, `WIFSIGNALED` and
//! `WTERMSIG` (libc's definitions) written out, so the proof sees them.

pub(super) fn decode_wait_status(status: i32) -> i32 {
    // WIFEXITED: the low seven bits are zero; WEXITSTATUS is bits 8 to 15.
    if (status & 0x7f) == 0 {
        (status >> 8) & 0xff
    } else if (status & 0x7f) != 0x7f {
        // WIFSIGNALED (`((status & 0x7f) + 1) as i8 >= 2`): 128 + WTERMSIG.
        128 + (status & 0x7f)
    } else {
        255
    }
}
