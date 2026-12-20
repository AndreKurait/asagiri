use vstd::prelude::*;

verus! {

/// A tab, LF, CR or NUL: a field or line separator of the guest's mount line.
spec fn separator(b: u8) -> bool {
    b == 0x09u8 || b == 0x0au8 || b == 0x0du8 || b == 0u8
}

fn wire_separator(s: &[u8]) -> (result: Option<u8>)
    ensures
        (forall|k: int| 0 <= k < s@.len() ==> !separator(#[trigger] s@[k])) <==> result is None,
        result matches Some(b) ==> separator(b),
        result matches Some(b) ==> exists|i: int| 0 <= i < s@.len() && s@[i] == b
            && forall|k: int| 0 <= k < i ==> !separator(#[trigger] s@[k]),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let s: [u8; 4] = [b'/', b'a', b'p', b'p'];
    let r = wire_separator(&s);
    assert(r is None);
    let s: [u8; 0] = [];
    let r = wire_separator(&s);
    assert(r is None);
    // The first separator is the one named: a newline before a tab.
    let s: [u8; 5] = [b'a', b'\n', b'b', b'\t', b'c'];
    let r = wire_separator(&s);
    assert(r == Some(0x0au8));
    let s: [u8; 2] = [b'x', 0];
    let r = wire_separator(&s);
    assert(r == Some(0u8));
    let s: [u8; 1] = [b'\r'];
    let r = wire_separator(&s);
    assert(r == Some(0x0du8));
    // Other control bytes and a space pass.
    let s: [u8; 3] = [0x0b, b' ', 0x1f];
    let r = wire_separator(&s);
    assert(r is None);
}

}
