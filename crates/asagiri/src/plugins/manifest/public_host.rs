//! A public DNS host name, read over its bytes: the rule for the address of a
//! plugin's settings link and of the shares a plugin may have the window open.
//! At most 253 bytes and at least two labels between dots; each label is 1 to
//! 63 bytes of a-z, 0-9 and `-`, neither starting nor ending with `-`, and not
//! `localhost`, `localhost4` or `localhost6`; the last label is two or more
//! letters or an `xn--` name, and not `localdomain`, `localhost`, `local`,
//! `internal`, `lan`, `home` or `corp`; and the name is not `home.arpa` or a
//! name under it.

/// `localhost`, a label and a top level the name may not have.
#[allow(clippy::byte_char_slices)]
const LOCALHOST: [u8; 9] = [b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't'];
/// The other top levels of private names.
#[allow(clippy::byte_char_slices)]
const LOCALDOMAIN: [u8; 11] = [b'l', b'o', b'c', b'a', b'l', b'd', b'o', b'm', b'a', b'i', b'n'];
#[allow(clippy::byte_char_slices)]
const LOCAL: [u8; 5] = [b'l', b'o', b'c', b'a', b'l'];
#[allow(clippy::byte_char_slices)]
const INTERNAL: [u8; 8] = [b'i', b'n', b't', b'e', b'r', b'n', b'a', b'l'];
#[allow(clippy::byte_char_slices)]
const LAN: [u8; 3] = [b'l', b'a', b'n'];
#[allow(clippy::byte_char_slices)]
const HOME: [u8; 4] = [b'h', b'o', b'm', b'e'];
#[allow(clippy::byte_char_slices)]
const CORP: [u8; 4] = [b'c', b'o', b'r', b'p'];
/// The prefix of an IDN top level.
#[allow(clippy::byte_char_slices)]
const XN: [u8; 4] = [b'x', b'n', b'-', b'-'];
/// `home.arpa`, which the name may not be,
#[allow(clippy::byte_char_slices)]
const HOME_ARPA: [u8; 9] = [b'h', b'o', b'm', b'e', b'.', b'a', b'r', b'p', b'a'];
/// nor end with.
#[allow(clippy::byte_char_slices)]
const UNDER_HOME_ARPA: [u8; 10] = [b'.', b'h', b'o', b'm', b'e', b'.', b'a', b'r', b'p', b'a'];

/// A public DNS host name: at least two lowercase a-z/0-9/"-" labels with no
/// leading or trailing "-", a last label of at least two a-z letters or an
/// `xn--` IDN top level, no `localhost`, `localhost4` or `localhost6` label,
/// and not `.localdomain`, `.localhost`, `.local`, `.internal`, `.lan`,
/// `.home`, `.corp`, `home.arpa` or `.home.arpa`.
#[allow(clippy::manual_is_ascii_check)]
pub fn public_host(s: &str) -> bool {
    let s = s.as_bytes();
    if s.len() > 253 {
        return false;
    }
    let mut start = 0usize;
    loop {
        let mut end = start;
        while end < s.len() && s[end] != b'.' {
            end += 1;
        }
        let label = &s[start..end];
        if label.is_empty() || label.len() > 63 || label[0] == b'-' || label[label.len() - 1] == b'-' {
            return false;
        }
        let mut letters = true;
        let mut index = 0usize;
        while index < label.len() {
            let b = label[index];
            if !matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-') {
                return false;
            }
            if !matches!(b, b'a'..=b'z') {
                letters = false;
            }
            index += 1;
        }
        if label == LOCALHOST || (label.len() == 10 && label.starts_with(&LOCALHOST) && matches!(label[9], b'4' | b'6')) {
            return false;
        }
        if end == s.len() {
            // The last label, the top level: a name has at least one label before it.
            let tld = (label.len() >= 2 && letters) || (label.len() > 4 && label.starts_with(&XN));
            let private = label == LOCALDOMAIN
                || label == LOCALHOST
                || label == LOCAL
                || label == INTERNAL
                || label == LAN
                || label == HOME
                || label == CORP;
            return start > 0 && tld && !private && s != HOME_ARPA && !s.ends_with(&UNDER_HOME_ARPA);
        }
        start = end + 1;
    }
}
