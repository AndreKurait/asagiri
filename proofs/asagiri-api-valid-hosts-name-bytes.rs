use vstd::prelude::*;

verus! {

// An ASCII control character: what u8::is_ascii_control accepts.
spec fn control(b: u8) -> bool {
    b <= 0x1f || b == 0x7f
}

fn valid_hosts_name_bytes(name: &[u8]) -> (result: bool)
    ensures
        result == (name@.len() > 0 && forall|i: int| 0 <= i < name@.len() ==> !control(#[trigger] name@[i])),
        name@.len() == 0 ==> !result,
        (exists|i: int| 0 <= i < name@.len() && control(#[trigger] name@[i])) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let db: [u8; 2] = [b'd', b'b'];
    assert forall|i: int| 0 <= i < 2 implies !control(#[trigger] db@[i]) by {
        assert(0 <= i < 2);
    }
    let ok = valid_hosts_name_bytes(&db);
    assert(ok);
    let edges: [u8; 5] = [0x20u8, b'-', b'_', 0x7eu8, 0x80u8];
    assert forall|i: int| 0 <= i < 5 implies !control(#[trigger] edges@[i]) by {
        assert(0 <= i < 5);
    }
    let ok = valid_hosts_name_bytes(&edges);
    assert(ok);
    let newline: [u8; 3] = [b'd', b'b', b'\n'];
    assert(control(newline@[2]));
    let refused = valid_hosts_name_bytes(&newline);
    assert(!refused);
    let nul: [u8; 1] = [0u8];
    assert(control(nul@[0]));
    let refused = valid_hosts_name_bytes(&nul);
    assert(!refused);
    let unit_separator: [u8; 2] = [b'a', 0x1fu8];
    assert(control(unit_separator@[1]));
    let refused = valid_hosts_name_bytes(&unit_separator);
    assert(!refused);
    let delete: [u8; 2] = [0x7fu8, b'a'];
    assert(control(delete@[0]));
    let refused = valid_hosts_name_bytes(&delete);
    assert(!refused);
    let empty: [u8; 0] = [];
    let refused = valid_hosts_name_bytes(&empty);
    assert(!refused);
}

}
