//! A wait status as a shell reports it: the exit code, or 128 + the signal.
//! The tests are Linux's `WIFEXITED`, `WEXITSTATUS`, `WIFSIGNALED` and
//! `WTERMSIG` (libc's definitions) written out, so the proof sees them.

pub(super) fn exit_code(status: i32) -> i32 {
    // WIFEXITED: the low seven bits are zero; WEXITSTATUS is bits 8 to 15.
    if (status & 0x7f) == 0 {
        (status >> 8) & 0xff
    } else if (status & 0x7f) != 0x7f {
        // WIFSIGNALED (low bits neither 0 nor 0x7f): 128 + WTERMSIG.
        128 + (status & 0x7f)
    } else {
        1
    }
}
