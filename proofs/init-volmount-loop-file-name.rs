use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// How many bytes of the backing path fit before the terminating NUL.
spec fn kept(len: int) -> int {
    if len < 63 { len } else { 63 }
}

fn loop_file_name(backing: &[u8]) -> (result: [u8; LO_NAME_SIZE])
    ensures
        result@.len() == 64,
        forall|k: int| 0 <= k < kept(backing@.len() as int) ==> #[trigger] result@[k] == backing@[k],
        forall|k: int| kept(backing@.len() as int) <= k < 64 ==> #[trigger] result@[k] == 0u8,
        result@[63] == 0u8,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // No path: all zeros.
    let empty: [u8; 0] = [];
    let none = loop_file_name(&empty);
    assert(none@[0] == 0u8);
    assert(none@[63] == 0u8);
    // A short path is copied and NUL-terminated right after it.
    let short = [b'/', b'i', b'm', b'g'];
    let s = loop_file_name(&short);
    assert(s@[0] == b'/');
    assert(s@[3] == b'g');
    assert(s@[4] == 0u8);
    // 63 bytes: all kept, the last byte is the NUL.
    let exact = [b'a'; 63];
    let e = loop_file_name(&exact);
    assert(e@[62] == b'a');
    assert(e@[63] == 0u8);
    // 64 bytes and more: truncated to 63, the last byte is still the NUL.
    let full = [b'b'; 64];
    let f = loop_file_name(&full);
    assert(f@[62] == b'b');
    assert(f@[63] == 0u8);
    let long = [b'c'; 120];
    let l = loop_file_name(&long);
    assert(l@[0] == b'c');
    assert(l@[62] == b'c');
    assert(l@[63] == 0u8);
}

}
