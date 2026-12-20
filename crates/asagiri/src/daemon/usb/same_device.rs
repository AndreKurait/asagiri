//! Whether two USB devices are the same one, to know a device again when it
//! comes back. Each is `(vendor, product, serial, location)`: by serial
//! number when it has one (it may come back in another port), else by the
//! port, which tells two alike devices with no serial number apart.

pub(super) fn same_device(this: (u16, u16, &[u8], &[u8]), other: (u16, u16, &[u8], &[u8])) -> bool {
    this.0 == other.0 && this.1 == other.1 && if this.2.is_empty() { other.2.is_empty() && this.3 == other.3 } else { this.2 == other.2 }
}
