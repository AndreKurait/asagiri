use vstd::prelude::*;

verus! {

// 'r', 'w' or 'm'.
spec fn perm(b: u8) -> bool {
    b == 114u8 || b == 119u8 || b == 109u8
}

// Some byte before `n` is `b`.
spec fn seen(s: Seq<u8>, n: int, b: u8) -> bool {
    exists|j: int| 0 <= j < n && #[trigger] s[j] == b
}

// Every byte is one of r, w, m, and no byte repeats.
spec fn valid(s: Seq<u8>) -> bool {
    (forall|j: int| 0 <= j < s.len() ==> perm(#[trigger] s[j]))
        && (forall|i: int, j: int| 0 <= i < j < s.len() ==> #[trigger] s[i] != #[trigger] s[j])
}

fn device_permissions_ok(raw: &[u8]) -> (result: bool)
    ensures
        result == valid(raw@),
        result ==> raw@.len() <= 3,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let ok = device_permissions_ok(&empty);
    assert(ok);
    let rwm: [u8; 3] = [b'r', b'w', b'm'];
    let ok = device_permissions_ok(&rwm);
    assert(ok);
    let mr: [u8; 2] = [b'm', b'r'];
    let ok = device_permissions_ok(&mr);
    assert(ok);
    let w: [u8; 1] = [b'w'];
    let ok = device_permissions_ok(&w);
    assert(ok);
    let rr: [u8; 2] = [b'r', b'r'];
    let ok = device_permissions_ok(&rr);
    assert(rr@[0] == rr@[1]);
    assert(!ok);
    let rwmx: [u8; 4] = [b'r', b'w', b'm', b'x'];
    let ok = device_permissions_ok(&rwmx);
    assert(!perm(rwmx@[3]));
    assert(!ok);
    let upper: [u8; 2] = [b'R', b'W'];
    let ok = device_permissions_ok(&upper);
    assert(!perm(upper@[0]));
    assert(!ok);
    let high: [u8; 1] = [0xC3];
    let ok = device_permissions_ok(&high);
    assert(!perm(high@[0]));
    assert(!ok);
}

}
