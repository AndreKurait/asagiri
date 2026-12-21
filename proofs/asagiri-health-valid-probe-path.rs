use vstd::prelude::*;

verus! {

// A byte that may stand in a request target: printable ASCII other than space
// (so never space, tab, CR, LF, NUL, DEL or a non-ASCII byte).
pub open spec fn graphic(b: u8) -> bool {
    0x21 <= b && b <= 0x7e
}

pub open spec fn probe_path(p: Seq<u8>) -> bool {
    p.len() > 0 && p[0] == b'/' && forall|i: int| 0 <= i < p.len() ==> graphic(#[trigger] p[i])
}

fn valid_probe_path(path: &[u8]) -> (result: bool)
    ensures
        result == probe_path(path@),
        result ==> path@.len() > 0 && path@[0] == b'/',
        result ==> forall|i: int| 0 <= i < path@.len() ==> (#[trigger] path@[i] != b'\r' && path@[i] != b'\n' && path@[i] != b' ' && path@[i] != 0u8),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = valid_probe_path(&empty);
    assert(!r);
    let root: [u8; 1] = [b'/'];
    let r = valid_probe_path(&root);
    assert(r);
    let version: [u8; 8] = [b'/', b'v', b'e', b'r', b's', b'i', b'o', b'n'];
    assert(probe_path(version@));
    let r = valid_probe_path(&version);
    assert(r);
    let edges: [u8; 3] = [b'/', b'!', b'~'];
    assert(probe_path(edges@));
    let r = valid_probe_path(&edges);
    assert(r);
    let relative: [u8; 7] = [b'v', b'e', b'r', b's', b'i', b'o', b'n'];
    let r = valid_probe_path(&relative);
    assert(!r);
    let crlf: [u8; 4] = [b'/', b'a', b'\r', b'\n'];
    assert(!graphic(crlf@[2]));
    let r = valid_probe_path(&crlf);
    assert(!r);
    let space: [u8; 3] = [b'/', b' ', b'a'];
    assert(!graphic(space@[1]));
    let r = valid_probe_path(&space);
    assert(!r);
    let del: [u8; 2] = [b'/', 0x7fu8];
    assert(!graphic(del@[1]));
    let r = valid_probe_path(&del);
    assert(!r);
    let accent: [u8; 3] = [b'/', 0xc3u8, 0xa9u8];
    assert(!graphic(accent@[1]));
    let r = valid_probe_path(&accent);
    assert(!r);
}

}
