//! Whether the source half of a volume copy succeeded, from the exit code of
//! the source's GNU tar (none when a signal ended it): 0 always; 1 ("file
//! changed as we read it", given only after the whole archive was written)
//! only with `force` and once the extract succeeded (Kiri-485); nothing else.

pub(super) fn read_ok(code: Option<i32>, force: bool, extracted: bool) -> bool {
    match code {
        Some(0) => true,
        Some(1) => force && extracted,
        _ => false,
    }
}
