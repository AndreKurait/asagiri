//! A name or a mirror as a TOML basic string for buildkitd.toml (mirror.rs).
//! Proved for every input by proofs/asagiri-mirror-quoted.rs.

/// The digits of a `\u` escape, upper case as `{:04X}` writes them.
const UPPER_HEX: [char; 16] = ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'A', 'B', 'C', 'D', 'E', 'F'];

/// A TOML basic string. A name or a mirror goes into buildkitd.toml, and one
/// with a quote, a backslash or a control character in it would close or
/// break the string: buildkitd would refuse the whole file, so every build
/// would fail, and the image that carried the name is recorded, so it would
/// keep failing.
pub(super) fn quoted(s: &str) -> String {
    let mut out = String::new();
    out.push('"');
    for c in s.chars() {
        // Each character is written as its escape or as itself.
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                // `\u00XX`: every such code point is below 0x80.
                let code = c as u32;
                out.push_str("\\u00");
                out.push(UPPER_HEX[(code >> 4) as usize]);
                out.push(UPPER_HEX[(code & 0x0f) as usize]);
            }
            c => out.push(c),
        }
    }
    // The closing quote.
    out.push('"');
    out
}
