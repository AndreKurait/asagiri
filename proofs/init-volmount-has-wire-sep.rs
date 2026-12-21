use vstd::prelude::*;

verus! {

// TAB, LF, CR or NUL: a byte that would forge a field or a line on the wire.
spec fn wire(b: u8) -> bool {
    b == 9u8 || b == 10u8 || b == 13u8 || b == 0u8
}

fn has_wire_sep(s: &[u8]) -> (result: bool)
    ensures
        result == exists|k: int| 0 <= k < s@.len() && wire(#[trigger] s@[k]),
        !result ==> forall|k: int| 0 <= k < s@.len() ==> !wire(#[trigger] s@[k]),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let none = has_wire_sep(&empty);
    assert(!none);
    let plain = [b's', b'i', b'z', b'e', b'=', b'6', b'4', b'm', b' ', 0x7fu8];
    let ok = has_wire_sep(&plain);
    assert(!ok);
    let tab = [b'a', b'\t'];
    let t = has_wire_sep(&tab);
    assert(tab@[1] == 9u8);
    assert(t);
    let lf = [b'\n', b'a'];
    let l = has_wire_sep(&lf);
    assert(lf@[0] == 10u8);
    assert(l);
    let cr = [b'a', b'\r', b'b'];
    let c = has_wire_sep(&cr);
    assert(cr@[1] == 13u8);
    assert(c);
    let nul = [b'a', 0u8];
    let n = has_wire_sep(&nul);
    assert(nul@[1] == 0u8);
    assert(n);
}

}
