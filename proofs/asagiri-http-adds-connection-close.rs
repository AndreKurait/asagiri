use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn connection() -> Seq<u8> {
    seq![b'c', b'o', b'n', b'n', b'e', b'c', b't', b'i', b'o', b'n']
}

/// `b` is the lower-case letter `n` in either ASCII case.
spec fn either_case(b: u8, n: u8) -> bool {
    b == n || b as int == n as int - 32
}

/// A line of `s` starts at `i` with the name `Connection`, in any ASCII
/// case, followed by `:`.
spec fn names_at(s: Seq<u8>, i: int) -> bool {
    0 <= i && i + 10 < s.len()
    && (i == 0 || s[i - 1] == 0x0au8)
    && s[i + 10] == 0x3au8
    && forall|k: int| 0 <= k < 10 ==> either_case(#[trigger] s[i + k], connection()[k])
}

spec fn names_connection(s: Seq<u8>) -> bool {
    exists|i: int| #[trigger] names_at(s, i)
}

fn adds_connection_close(status: u16, closing: bool, extra: &[u8]) -> (result: bool)
    ensures
        result == (status >= 200 && closing && !names_connection(extra@)),
        status < 200 ==> !result,
        !closing ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none: [u8; 0] = [];
    let r = adds_connection_close(204, true, &none);
    assert(!names_connection(none@));
    assert(r);
    let r = adds_connection_close(200, true, &none);
    assert(r);
    let r = adds_connection_close(199, true, &none);
    assert(!r);
    let r = adds_connection_close(101, true, &none);
    assert(!r);
    let r = adds_connection_close(500, false, &none);
    assert(!r);
    // A short header names no Connection.
    let short: [u8; 6] = [b'X', b':', b' ', b'y', b'\r', b'\n'];
    let r = adds_connection_close(200, true, &short);
    assert(!names_connection(short@));
    assert(r);
    // `CONNECTION: Upgrade` on the second line.
    let upgrade: [u8; 17] = [b'X', b':', b'\r', b'\n', b'C', b'O', b'N', b'N', b'E', b'C', b'T', b'I', b'O', b'N', b':', b' ', b'u'];
    let r = adds_connection_close(200, true, &upgrade);
    assert(names_at(upgrade@, 4)) by {
        assert(forall|k: int| 0 <= k < 10 ==> either_case(#[trigger] upgrade@[4 + k], connection()[k]));
    }
    assert(!r);
    let lower: [u8; 11] = [b'c', b'o', b'n', b'n', b'e', b'c', b't', b'i', b'o', b'n', b':'];
    let r = adds_connection_close(204, true, &lower);
    assert(names_at(lower@, 0)) by {
        assert(forall|k: int| 0 <= k < 10 ==> either_case(#[trigger] lower@[k], connection()[k]));
    }
    assert(!r);
}

}
