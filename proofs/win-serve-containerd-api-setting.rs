use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn containerd_api_bytes(value: Option<&[u8]>) -> (result: bool)
    ensures
        result <==> (match value { Some(v) => v@.len() == 1 && v@[0] == 0x31u8, None => false }),
        value.is_none() ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let unset = containerd_api_bytes(None);
    assert(!unset);
    let one: [u8; 1] = [0x31];
    let on = containerd_api_bytes(Some(one.as_slice()));
    assert(on);
    let empty: [u8; 0] = [];
    let blank = containerd_api_bytes(Some(empty.as_slice()));
    assert(!blank);
    let zero: [u8; 1] = [0x30];
    let off = containerd_api_bytes(Some(zero.as_slice()));
    assert(!off);
    let two: [u8; 2] = [0x31, 0x31];
    let eleven = containerd_api_bytes(Some(two.as_slice()));
    assert(!eleven);
    let spaced: [u8; 2] = [0x20, 0x31];
    let leading = containerd_api_bytes(Some(spaced.as_slice()));
    assert(!leading);
    let trailing_space: [u8; 2] = [0x31, 0x20];
    let trailing = containerd_api_bytes(Some(trailing_space.as_slice()));
    assert(!trailing);
}

}
