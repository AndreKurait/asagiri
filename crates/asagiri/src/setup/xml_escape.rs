//! Text for the Docker socket plist: `&`, `<`, `>` and `"` written as the
//! entities `&amp;`, `&lt;`, `&gt;` and `&quot;`, every other character kept,
//! so a path cannot end a string or open a tag.
//! proofs/asagiri-setup-xml-escape.rs verifies this exact function with Verus.

pub(super) fn xml_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c == '&' {
            out.push_str("&amp;");
        } else if c == '<' {
            out.push_str("&lt;");
        } else if c == '>' {
            out.push_str("&gt;");
        } else if c == '"' {
            out.push_str("&quot;");
        } else {
            out.push(c);
        }
    }
    out
}
