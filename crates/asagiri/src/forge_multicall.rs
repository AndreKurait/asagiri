//! Whether `argv[0]` names the Forge multicall binary: its last path component
//! (after the last `/` or `\`) is `asagiri-forge`, or `asagiri-forge.exe`,
//! in any ASCII case.

#[allow(clippy::byte_char_slices)]
#[allow(clippy::manual_is_ascii_check)]
#[allow(clippy::question_mark)]
pub(super) fn forge_multicall_name(argv0: Option<&str>) -> Option<&'static str> {
    let bytes = match argv0 {
        Some(raw) => raw.as_bytes(),
        None => return None,
    };
    let name = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'f', b'o', b'r', b'g', b'e', b'.', b'e', b'x', b'e'];
    // The last path component starts after the last separator.
    let mut start = bytes.len();
    while start > 0 && bytes[start - 1] != b'/' && bytes[start - 1] != b'\\' {
        start -= 1;
    }
    // The bare name, or the name with one Windows extension.
    let len = bytes.len() - start;
    if len != 13 && len != 17 {
        return None;
    }
    let mut index = 0;
    while index < len {
        let want = name[index];
        let got = bytes[start + index];
        let same = got == want || (matches!(want, b'a'..=b'z') && got == want - 32);
        if !same {
            return None;
        }
        index += 1;
    }
    Some("asagiri-forge")
}
