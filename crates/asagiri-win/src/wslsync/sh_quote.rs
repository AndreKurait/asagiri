//! `s` as one sh word: put in single quotes, each `'` in it written as
//! `'\''` (close the quotes, an escaped quote, open them again).

pub(crate) fn sh_quote(s: &str) -> String {
    let mut out = String::new();
    out.push('\'');
    for c in s.chars() {
        if c == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}
