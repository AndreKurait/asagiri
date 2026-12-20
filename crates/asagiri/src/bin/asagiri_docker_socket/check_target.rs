//! The byte-level gate on the symlink target the root-run helper is given:
//! nonempty, free of NUL, CR and LF, and absolute (starting with `/`, which is
//! what `Path::is_absolute` means on Unix).

/// Why a target path is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TargetFault {
    /// The path is empty or holds a NUL, CR or LF byte.
    InvalidCharacters,
    /// The path does not start with `/`.
    NotAbsolute,
}

pub(super) fn check_target(bytes: &[u8]) -> Result<(), TargetFault> {
    if bytes.is_empty() {
        return Err(TargetFault::InvalidCharacters);
    }
    let mut index = 0usize;
    while index < bytes.len() {
        if matches!(bytes[index], b'\0' | b'\n' | b'\r') {
            return Err(TargetFault::InvalidCharacters);
        }
        index += 1;
    }
    if bytes[0] != b'/' {
        return Err(TargetFault::NotAbsolute);
    }
    Ok(())
}
