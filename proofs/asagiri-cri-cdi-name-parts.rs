use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:vendor */
/* EXECUTABLE_ITEMS:name */

spec fn letter(b: u8) -> bool {
    (b'a' <= b <= b'z') || (b'A' <= b <= b'Z')
}

spec fn alnum(b: u8) -> bool {
    letter(b) || (b'0' <= b <= b'9')
}

// A byte a vendor or class may hold.
spec fn kind_byte(b: u8) -> bool {
    alnum(b) || b == b'.' || b == b'_' || b == b'-'
}

// A byte a device name may hold: a kind byte or ':'.
spec fn name_byte(b: u8) -> bool {
    kind_byte(b) || b == b':'
}

spec fn vendor_valid(s: Seq<u8>) -> bool {
    1 <= s.len() <= 128 && letter(s[0]) && alnum(s[s.len() - 1])
        && forall|j: int| 0 <= j < s.len() ==> kind_byte(#[trigger] s[j])
}

spec fn name_valid(s: Seq<u8>) -> bool {
    1 <= s.len() <= 128 && alnum(s[0])
        && forall|j: int| 0 <= j < s.len() ==> name_byte(#[trigger] s[j])
}

fn vendor_or_class_ok(s: &[u8]) -> (result: bool)
    ensures
        result == vendor_valid(s@),
        result ==> 1 <= s@.len() <= 128,
        result ==> forall|j: int| 0 <= j < s@.len() ==> s@[j] != b'/' && s@[j] != b'=' && s@[j] != b':',
{
/* EXECUTABLE_BODY:vendor */
}

fn device_name_ok(name: &[u8]) -> (result: bool)
    ensures
        result == name_valid(name@),
        result ==> 1 <= name@.len() <= 128,
        result ==> forall|j: int| 0 <= j < name@.len() ==> name@[j] != b'/' && name@[j] != b'=' && name@[j] != b',' && name@[j] > 32,
{
/* EXECUTABLE_BODY:name */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = vendor_or_class_ok(&empty);
    assert(!r);
    let nvidia: [u8; 10] = [b'n', b'v', b'i', b'd', b'i', b'a', b'.', b'c', b'o', b'm'];
    let r = vendor_or_class_ok(&nvidia);
    assert(r);
    let gpu: [u8; 3] = [b'g', b'p', b'u'];
    let r = vendor_or_class_ok(&gpu);
    assert(r);
    let one: [u8; 1] = [b'a'];
    let r = vendor_or_class_ok(&one);
    assert(r);
    let digit_first: [u8; 4] = [b'1', b'b', b'a', b'd'];
    let r = vendor_or_class_ok(&digit_first);
    assert(!letter(digit_first@[0]));
    assert(!r);
    let dash_last: [u8; 2] = [b'a', b'-'];
    let r = vendor_or_class_ok(&dash_last);
    assert(!alnum(dash_last@[1]));
    assert(!r);
    let slash: [u8; 3] = [b'a', b'/', b'b'];
    let r = vendor_or_class_ok(&slash);
    assert(!kind_byte(slash@[1]));
    assert(!r);
    let longest = [b'a'; 128];
    let r = vendor_or_class_ok(&longest);
    assert(longest@[0] == b'a' && longest@[127] == b'a');
    assert(r);
    let too_long = [b'a'; 129];
    let r = vendor_or_class_ok(&too_long);
    assert(!r);

    let r = device_name_ok(&empty);
    assert(!r);
    let dev0: [u8; 5] = [b'd', b'e', b'v', b':', b'0'];
    let r = device_name_ok(&dev0);
    assert(r);
    let all: [u8; 3] = [b'a', b'l', b'l'];
    let r = device_name_ok(&all);
    assert(r);
    let zero: [u8; 1] = [b'0'];
    let r = device_name_ok(&zero);
    assert(r);
    let colon_last: [u8; 2] = [b'0', b':'];
    let r = device_name_ok(&colon_last);
    assert(r);
    let dash_first: [u8; 4] = [b'-', b'b', b'a', b'd'];
    let r = device_name_ok(&dash_first);
    assert(!alnum(dash_first@[0]));
    assert(!r);
    let equals: [u8; 3] = [b'a', b'=', b'b'];
    let r = device_name_ok(&equals);
    assert(!name_byte(equals@[1]));
    assert(!r);
    let longest = [b'0'; 128];
    let r = device_name_ok(&longest);
    assert(longest@[0] == b'0');
    assert(r);
    let too_long = [b'0'; 129];
    let r = device_name_ok(&too_long);
    assert(!r);
}

}
