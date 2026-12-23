//! `'…'` for sh: one single-quoted word that sh reads back as exactly the input.
//!
//! Every `'` in the input becomes `'\''` (close the quotes, an escaped quote, reopen).
//! proofs/asagiri-setup-sh-quote.rs verifies this exact function body with Verus.

pub(super) fn sh_quote(s: &str) -> String {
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
