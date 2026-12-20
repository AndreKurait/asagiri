//! The AppleScript that runs `command` as root behind the administrator prompt `why`.
//!
//! None when either text contains NUL, CR or LF. Otherwise each text goes into
//! an AppleScript string literal with `\` written as `\\` and `"` as `\"`, so no
//! input can end its literal early (`\"` in the input becomes `\\\"`, never `\\"`).
//! proofs/asagiri-setup-apple-script-text.rs verifies this exact function body with Verus.

pub(super) fn apple_script_text(command: &str, why: &str) -> Option<String> {
    let mut out = String::new();
    out.push_str("do shell script \"");
    for c in command.chars() {
        if c == '\0' || c == '\r' || c == '\n' {
            return None;
        }
        if c == '\\' || c == '"' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push_str("\" with prompt \"");
    for c in why.chars() {
        if c == '\0' || c == '\r' || c == '\n' {
            return None;
        }
        if c == '\\' || c == '"' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push_str("\" with administrator privileges");
    Some(out)
}
