//! A 64-hex name is an anonymous volume (and a 64-hex digest an image's
//! id): exactly 64 bytes, every one an ASCII hexadecimal digit of either case.

pub(super) fn anonymous(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.len() != 64 {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' => index += 1,
            _ => return false,
        }
    }
    true
}
