use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The low byte of a 16-bit setup field, as the device's 8-bit argument.
spec fn low(v: u16) -> u8 {
    v as u8
}

// That byte is the field's remainder modulo 256 (little-endian low byte).
proof fn low_is_remainder(v: u16)
    ensures
        low(v) as u16 == v % 256,
{
    assert(v as u8 as u16 == v % 256) by (bit_vector);
}

fn route(ep: u8, request_type: u8, request: u8, value: u16, index: u16) -> (result: Route)
    ensures
        ep != 0 ==> result == Route::Transfer,
        ep == 0 && request_type == 0 && request == 9 ==> result == Route::SetConfiguration(low(value)),
        ep == 0 && request_type == 1 && request == 11 ==> result == Route::SetInterface(low(index), low(value)),
        ep == 0 && request_type == 2 && request == 1 && value == 0 ==> result == Route::ClearHalt(low(index)),
        ep == 0 && !(request_type == 0 && request == 9) && !(request_type == 1 && request == 11)
            && !(request_type == 2 && request == 1 && value == 0) ==> result == Route::Control,
        result == Route::Transfer <==> ep != 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = route(1, 0, 9, 1, 0);
    assert(r == Route::Transfer);
    let r = route(0x81, 0x02, 1, 0, 0x81);
    assert(r == Route::Transfer);
    proof {
        low_is_remainder(0x0102);
        low_is_remainder(0x0203);
        low_is_remainder(0x0405);
        low_is_remainder(0x0181);
    }
    let r = route(0, 0, 9, 0x0102, 0);
    assert(r == Route::SetConfiguration(2));
    let r = route(0, 1, 11, 0x0203, 0x0405);
    assert(r == Route::SetInterface(5, 3));
    let r = route(0, 2, 1, 0, 0x0181);
    assert(r == Route::ClearHalt(0x81));
    // CLEAR_FEATURE of another feature, and the right requests with another
    // recipient, go to the generic call.
    let r = route(0, 2, 1, 1, 0x81);
    assert(r == Route::Control);
    let r = route(0, 0x80, 9, 1, 0);
    assert(r == Route::Control);
    let r = route(0, 0, 11, 1, 0);
    assert(r == Route::Control);
    let r = route(0, 0x80, 6, 0x0100, 0);
    assert(r == Route::Control);
}

}
