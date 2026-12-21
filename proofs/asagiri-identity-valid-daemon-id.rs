use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// A byte a daemon ID may hold: an ASCII letter or digit, `-` or `:`.
spec fn id_byte(b: u8) -> bool {
    (0x30u8 <= b && b <= 0x39u8) || (0x61u8 <= b && b <= 0x7au8) || (0x41u8 <= b && b <= 0x5au8) || b == 0x2du8 || b == 0x3au8
}

fn valid_daemon_id(id: &[u8]) -> (result: bool)
    ensures
        result <==> (1 <= id@.len() <= 128 && forall|k: int| 0 <= k < id@.len() ==> id_byte(#[trigger] id@[k])),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = valid_daemon_id(&empty);
    assert(!r);
    let one = [b'Z'];
    let r = valid_daemon_id(&one);
    assert(r);
    let marks = [b'-', b':', b'0', b'9', b'a', b'z', b'A'];
    let r = valid_daemon_id(&marks);
    assert(r);
    let dot = [b'a', b'.'];
    let r = valid_daemon_id(&dot);
    assert(!id_byte(dot@[1]));
    assert(!r);
    let space = [b' ', b'a'];
    let r = valid_daemon_id(&space);
    assert(!id_byte(space@[0]));
    assert(!r);
    let high = [b'a', 0xc3u8];
    let r = valid_daemon_id(&high);
    assert(!id_byte(high@[1]));
    assert(!r);
    let longest = [b'a'; 128];
    let r = valid_daemon_id(&longest);
    assert(forall|k: int| 0 <= k < 128 ==> longest@[k] == b'a');
    assert(r);
    let too_long = [b'a'; 129];
    let r = valid_daemon_id(&too_long);
    assert(!r);
}

}
