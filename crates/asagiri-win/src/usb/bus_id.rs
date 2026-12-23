//! The bus id handed to an elevated `usbipd bind` and `usbipd attach`: at
//! most 16 bytes, two non-empty runs of ASCII digits joined by one `-`
//! (`1-3`, `12-10`), so nothing else can reach the command line.

pub(super) fn valid_bus_id(bus: &[u8]) -> bool {
    if bus.len() > 16 {
        return false;
    }
    let mut dash = bus.len();
    let mut index = 0usize;
    while index < bus.len() {
        match bus[index] {
            b'-' => {
                if dash < bus.len() {
                    return false;
                }
                dash = index;
            }
            b'0'..=b'9' => {}
            _ => return false,
        }
        index += 1;
    }
    dash > 0 && dash + 1 < bus.len()
}
