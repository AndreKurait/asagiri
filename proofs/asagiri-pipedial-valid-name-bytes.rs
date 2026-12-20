use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The first nine bytes are `\\.\pipe\`, each letter in either case.
spec fn pipe_prefix(s: Seq<u8>) -> bool {
    s.len() >= 9 && s[0] == 92u8 && s[1] == 92u8 && s[2] == 46u8 && s[3] == 92u8
        && (s[4] == 112u8 || s[4] == 80u8) && (s[5] == 105u8 || s[5] == 73u8)
        && (s[6] == 112u8 || s[6] == 80u8) && (s[7] == 101u8 || s[7] == 69u8)
        && s[8] == 92u8
}

// A byte that cannot end the dial protocol's one line or a C string.
spec fn plain(b: u8) -> bool {
    b != 10u8 && b != 13u8 && b != 0u8
}

fn valid_name_bytes(name: &[u8]) -> (result: bool)
    ensures
        result == (9 < name@.len() <= 256 && pipe_prefix(name@)
            && forall|i: int| 0 <= i < name@.len() ==> plain(#[trigger] name@[i])),
        name@.len() <= 9 ==> !result,
        name@.len() > 256 ==> !result,
        result ==> forall|i: int| 0 <= i < name@.len() ==> #[trigger] name@[i] != 10u8 && name@[i] != 13u8,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // \\.\pipe\ctr-x
    let ok0: [u8; 14] = [92, 92, 46, 92, b'p', b'i', b'p', b'e', 92, b'c', b't', b'r', b'-', b'x'];
    assert(pipe_prefix(ok0@));
    assert forall|i: int| 0 <= i < 14 implies plain(#[trigger] ok0@[i]) by { assert(0 <= i < 14); }
    let yes = valid_name_bytes(&ok0);
    assert(yes);
    // \\.\PIPE\x, mixed case \\.\PiPe\x
    let ok1: [u8; 10] = [92, 92, 46, 92, b'P', b'I', b'P', b'E', 92, b'x'];
    assert(pipe_prefix(ok1@));
    assert forall|i: int| 0 <= i < 10 implies plain(#[trigger] ok1@[i]) by { assert(0 <= i < 10); }
    let yes = valid_name_bytes(&ok1);
    assert(yes);
    let ok2: [u8; 10] = [92, 92, 46, 92, b'P', b'i', b'P', b'e', 92, 0xc3];
    assert(pipe_prefix(ok2@));
    assert forall|i: int| 0 <= i < 10 implies plain(#[trigger] ok2@[i]) by { assert(0 <= i < 10); }
    let yes = valid_name_bytes(&ok2);
    assert(yes);
    // The longest accepted name: 256 bytes.
    let mut long: Vec<u8> = Vec::new();
    long.push(92); long.push(92); long.push(46); long.push(92);
    long.push(b'p'); long.push(b'i'); long.push(b'p'); long.push(b'e'); long.push(92);
    let mut n: usize = 9;
    while n < 256
        invariant
            9 <= n <= 256,
            long@.len() == n,
            pipe_prefix(long@),
            forall|i: int| 0 <= i < n ==> plain(#[trigger] long@[i]),
        decreases 256 - n,
    {
        long.push(b'x');
        n += 1;
    }
    let yes = valid_name_bytes(long.as_slice());
    assert(yes);
    // One byte more is refused.
    long.push(b'x');
    let no = valid_name_bytes(long.as_slice());
    assert(!no);
    // \\.\pipe\ with nothing after it.
    let bare: [u8; 9] = [92, 92, 46, 92, b'p', b'i', b'p', b'e', 92];
    let no = valid_name_bytes(&bare);
    assert(!no);
    // \\s\pipe\x: another host.
    let host: [u8; 10] = [92, 92, b's', 92, b'p', b'i', b'p', b'e', 92, b'x'];
    let no = valid_name_bytes(&host);
    assert(!no);
    // \\.\pipf\x, \\.\pipe/x: one prefix byte off.
    let off0: [u8; 10] = [92, 92, 46, 92, b'p', b'i', b'p', b'f', 92, b'x'];
    let no = valid_name_bytes(&off0);
    assert(!no);
    let off1: [u8; 10] = [92, 92, 46, 92, b'p', b'i', b'p', b'e', b'/', b'x'];
    let no = valid_name_bytes(&off1);
    assert(!no);
    // \\.\pipe\a<LF>b, <CR>, <NUL>
    let lf: [u8; 12] = [92, 92, 46, 92, b'p', b'i', b'p', b'e', 92, b'a', 10, b'b'];
    assert(!plain(lf@[10]));
    let no = valid_name_bytes(&lf);
    assert(!no);
    let cr: [u8; 10] = [92, 92, 46, 92, b'p', b'i', b'p', b'e', 92, 13];
    assert(!plain(cr@[9]));
    let no = valid_name_bytes(&cr);
    assert(!no);
    let nul: [u8; 11] = [92, 92, 46, 92, b'p', b'i', b'p', b'e', 92, b'a', 0];
    assert(!plain(nul@[10]));
    let no = valid_name_bytes(&nul);
    assert(!no);
    // /tmp/fifo and the empty name.
    let unix: [u8; 9] = [b'/', b't', b'm', b'p', b'/', b'f', b'i', b'f', b'o'];
    let no = valid_name_bytes(&unix);
    assert(!no);
    let empty: [u8; 0] = [];
    let no = valid_name_bytes(&empty);
    assert(!no);
}

}
