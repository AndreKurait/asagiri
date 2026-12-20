//! The file name stem `save_sbom` gives a saved SBOM, from the image's label:
//! every character outside `A-Z a-z 0-9 - _ .` becomes one `-` (the label is a
//! `str`, so only the first byte of a multi-byte character is counted), and a
//! stem of nothing but `-` and `.` (empty, `.`, `..`, `/`) becomes `image`, so
//! the stem always names one plain file inside Downloads.

// The prover reads byte ranges, not `u8::is_ascii_alphanumeric`.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn sbom_stem(file: &[u8]) -> Vec<u8> {
    let mut stem = Vec::new();
    let mut only_trimmed = true;
    let mut i = 0;
    while i < file.len() {
        let b = file[i];
        if matches!(b, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.') {
            stem.push(b);
            if b != b'-' && b != b'.' {
                only_trimmed = false;
            }
        } else if !matches!(b, 0x80..=0xBF) {
            stem.push(b'-');
        }
        i += 1;
    }
    if only_trimmed { vec![b'i', b'm', b'a', b'g', b'e'] } else { stem }
}
