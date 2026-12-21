//! Whether a sysfs directory name is a USB device (`1-2`, `1-2.3`), not one
//! of its interfaces (`1-2:1.0`) or anything else.

/// `1-2` or `1-2.3`: a USB device, not one of its interfaces (`1-2:1.0`).
/// Digits up to the first `-`, then only digits and dots.
pub(super) fn is_usb_device(name: &str) -> bool {
    let bytes = name.as_bytes();
    let mut bus = 0;
    while bus < bytes.len() && bytes[bus] != b'-' {
        match bytes[bus] {
            b'0'..=b'9' => bus += 1,
            _ => return false,
        }
    }
    if bus == 0 || bus == bytes.len() {
        return false;
    }
    let mut index = bus + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'0'..=b'9' | b'.' => index += 1,
            _ => return false,
        }
    }
    true
}
