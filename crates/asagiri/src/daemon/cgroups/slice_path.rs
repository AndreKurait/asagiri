//! Validate a systemd `.slice` unit name and expand it into its cgroup v2
//! hierarchy path, over bytes so that the prover can check it for every input
//! (proofs/asagiri-cgroups-slice-to-cgroup-path.rs).

/// Why a slice unit name was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SliceError {
    /// The name does not end with `.slice`.
    MissingSuffix,
    /// The stem is empty, starts or ends with `-`, or contains `--` or `..`.
    Invalid,
    /// The stem holds a byte other than ASCII letters, digits and `-_.:\`.
    InvalidCharacters,
    /// The first `-`-separated part of the stem is `system`, `user` or `init`.
    Reserved,
}

/// `a-b-c.slice` -> `/a.slice/a-b.slice/a-b-c.slice`; the checks run in the
/// order that decides which [`SliceError`] a name with several faults gets.
#[allow(clippy::byte_char_slices)]
pub(super) fn slice_cgroup_path(slice: &[u8]) -> Result<Vec<u8>, SliceError> {
    let suffix: [u8; 6] = [b'.', b's', b'l', b'i', b'c', b'e'];
    if slice.len() < 6 {
        return Err(SliceError::MissingSuffix);
    }
    let stem_len = slice.len() - 6;
    let mut suffix_index = 0;
    while suffix_index < 6 {
        if slice[stem_len + suffix_index] != suffix[suffix_index] {
            return Err(SliceError::MissingSuffix);
        }
        suffix_index += 1;
    }
    if stem_len == 0 || slice[0] == b'-' || slice[stem_len - 1] == b'-' {
        return Err(SliceError::Invalid);
    }
    let mut dash_index = 1;
    while dash_index < stem_len {
        if slice[dash_index - 1] == b'-' && slice[dash_index] == b'-' {
            return Err(SliceError::Invalid);
        }
        dash_index += 1;
    }
    let mut char_index = 0;
    while char_index < stem_len {
        if !matches!(slice[char_index], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b':' | b'\\') {
            return Err(SliceError::InvalidCharacters);
        }
        char_index += 1;
    }
    let mut dot_index = 1;
    while dot_index < stem_len {
        if slice[dot_index - 1] == b'.' && slice[dot_index] == b'.' {
            return Err(SliceError::Invalid);
        }
        dot_index += 1;
    }
    // Reject reserved host system/user/init slices so a CRI client cannot
    // place pod scopes directly into host daemon or user session slices.
    let mut root_len = 0;
    while root_len < stem_len && slice[root_len] != b'-' {
        root_len += 1;
    }
    let system = root_len == 6
        && slice[0] == b's'
        && slice[1] == b'y'
        && slice[2] == b's'
        && slice[3] == b't'
        && slice[4] == b'e'
        && slice[5] == b'm';
    let user = root_len == 4 && slice[0] == b'u' && slice[1] == b's' && slice[2] == b'e' && slice[3] == b'r';
    let init = root_len == 4 && slice[0] == b'i' && slice[1] == b'n' && slice[2] == b'i' && slice[3] == b't';
    if system || user || init {
        return Err(SliceError::Reserved);
    }
    // One component `/<stem up to here>.slice` at every '-' and at the end.
    let mut path = Vec::new();
    let mut end = 0;
    while end <= stem_len {
        if end == stem_len || slice[end] == b'-' {
            path.push(b'/');
            let mut copy_index = 0;
            while copy_index < end {
                path.push(slice[copy_index]);
                copy_index += 1;
            }
            let mut suffix_copy = 0;
            while suffix_copy < 6 {
                path.push(suffix[suffix_copy]);
                suffix_copy += 1;
            }
        }
        end += 1;
    }
    Ok(path)
}
