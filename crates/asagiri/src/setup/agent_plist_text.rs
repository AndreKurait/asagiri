//! A path as text of the LaunchAgent plist: `&` and `<` written as the
//! entities `&amp;` and `&lt;`, every other character kept, so a path cannot
//! open a tag (and so cannot add or forge a key). proofs/asagiri-setup-agent-plist-text.rs
//! verifies this exact function with Verus.

pub(super) fn agent_plist_text(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c == '&' {
            out.push_str("&amp;");
        } else if c == '<' {
            out.push_str("&lt;");
        } else {
            out.push(c);
        }
    }
    out
}
