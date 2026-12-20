//! Quoting one word for the root shell script that installs the helper.

/// `s` as one POSIX shell word: in single quotes, each `'` written as
/// `'\''` (close the quote, an escaped quote, open it again).
pub(super) fn sh_quote(s: &str) -> String {
    let mut out = String::new();
    out.push('\'');
    for ch in s.chars() {
        // Inside single quotes only a quote is special.
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    // The closing quote.
    out.push('\'');
    out
}
