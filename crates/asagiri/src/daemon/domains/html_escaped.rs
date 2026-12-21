//! Text made safe for the index and error pages: `&`, `<`, `>` and `"`
//! become `&amp;`, `&lt;`, `&gt;` and `&quot;`, every other byte stays. The
//! single quote is kept: every use is element text or a double-quoted
//! attribute. Only ASCII bytes are replaced, by ASCII, so UTF-8 stays UTF-8.

/// `&amp;`, byte by byte.
#[allow(clippy::byte_char_slices)]
const AMP: [u8; 5] = [b'&', b'a', b'm', b'p', b';'];
/// `&lt;`, byte by byte.
#[allow(clippy::byte_char_slices)]
const LT: [u8; 4] = [b'&', b'l', b't', b';'];
/// `&gt;`, byte by byte.
#[allow(clippy::byte_char_slices)]
const GT: [u8; 4] = [b'&', b'g', b't', b';'];
/// `&quot;`, byte by byte.
#[allow(clippy::byte_char_slices)]
const QUOT: [u8; 6] = [b'&', b'q', b'u', b'o', b't', b';'];

pub(super) fn html_escaped(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut index = 0;
    while index < s.len() {
        let b = s[index];
        if b == b'&' {
            out.extend_from_slice(AMP.as_slice());
        } else if b == b'<' {
            out.extend_from_slice(LT.as_slice());
        } else if b == b'>' {
            out.extend_from_slice(GT.as_slice());
        } else if b == b'"' {
            out.extend_from_slice(QUOT.as_slice());
        } else {
            out.push(b);
        }
        index += 1;
    }
    out
}
