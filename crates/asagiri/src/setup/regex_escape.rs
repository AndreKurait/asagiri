//! Text as a POSIX extended regular expression that matches only itself: a
//! backslash before each of `\ . ^ $ | ? * + ( ) [ ] { }`, every other
//! character kept. Builds the pgrep pattern for this app's own binary.
//! proofs/asagiri-setup-regex-escape.rs verifies this exact function with Verus.

pub(super) fn regex_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if matches!(c, '\\' | '.' | '^' | '$' | '|' | '?' | '*' | '+' | '(' | ')' | '[' | ']' | '{' | '}') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
