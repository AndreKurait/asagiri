use vstd::prelude::*;

verus! {

/// A device as the proof sees it: vendor, product, serial bytes, location bytes.
pub struct Dev {
    pub vendor: u16,
    pub product: u16,
    pub serial: Seq<u8>,
    pub location: Seq<u8>,
}

/// The same device: same vendor and product, and the same serial number when
/// it has one; with none, the other has none either and they are in one port.
pub open spec fn same(a: Dev, b: Dev) -> bool {
    &&& a.vendor == b.vendor
    &&& a.product == b.product
    &&& if a.serial.len() == 0 { b.serial.len() == 0 && a.location =~= b.location } else { a.serial =~= b.serial }
}

pub open spec fn dev(vendor: u16, product: u16, serial: Seq<u8>, location: Seq<u8>) -> Dev {
    Dev { vendor, product, serial, location }
}

proof fn same_is_reflexive(a: Dev)
    ensures same(a, a),
{
}

proof fn same_is_symmetric(a: Dev, b: Dev)
    ensures same(a, b) == same(b, a),
{
}

proof fn same_is_transitive(a: Dev, b: Dev, c: Dev)
    requires same(a, b), same(b, c),
    ensures same(a, c),
{
}

fn same_device(this: (u16, u16, &[u8], &[u8]), other: (u16, u16, &[u8], &[u8])) -> (result: bool)
    ensures
        result == same(dev(this.0, this.1, this.2@, this.3@), dev(other.0, other.1, other.2@, other.3@)),
        result ==> this.0 == other.0 && this.1 == other.1 && this.2@ == other.2@,
        result && this.2@.len() == 0 ==> this.3@ == other.3@,
        (this.2@.len() == 0) != (other.2@.len() == 0) ==> !result,
        this.0 == other.0 && this.1 == other.1 && this.2@.len() > 0 && this.2@ == other.2@ ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let serial: &[u8] = &[0x46u8, 0x34u8];
    let other_serial: &[u8] = &[0x46u8, 0x35u8];
    let none: &[u8] = &[];
    let port1: &[u8] = &[0x31u8];
    let port2: &[u8] = &[0x32u8];
    let moved = same_device((0x303a, 0x1001, serial, port1), (0x303a, 0x1001, serial, port2));
    assert(moved);
    let another_board = same_device((0x303a, 0x1001, serial, port1), (0x303a, 0x1001, other_serial, port1));
    assert(!another_board);
    let another_product = same_device((0x303a, 0x1001, serial, port1), (0x303a, 0x1002, serial, port1));
    assert(!another_product);
    let another_vendor = same_device((0x303a, 0x1001, serial, port1), (0x303b, 0x1001, serial, port1));
    assert(!another_vendor);
    let same_port = same_device((0x1a86, 0x7523, none, port1), (0x1a86, 0x7523, none, port1));
    assert(same_port);
    let other_port = same_device((0x1a86, 0x7523, none, port1), (0x1a86, 0x7523, none, port2));
    assert(!other_port);
    let gained_serial = same_device((0x1a86, 0x7523, none, port1), (0x1a86, 0x7523, serial, port1));
    assert(!gained_serial);
    let lost_serial = same_device((0x1a86, 0x7523, serial, port1), (0x1a86, 0x7523, none, port1));
    assert(!lost_serial);
}

}
