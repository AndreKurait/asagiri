use vstd::prelude::*;

verus! {

/// Some byte before `k` is `.` or `:`.
spec fn has_mark(s: Seq<u8>, k: int) -> bool {
    exists|j: int| 0 <= j < k && (#[trigger] s[j] == b'.' || s[j] == b':')
}

spec fn localhost() -> Seq<u8> {
    seq![b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't']
}

/// `k` is the position of the first `/`.
spec fn first_slash(s: Seq<u8>, k: int) -> bool {
    0 <= k < s.len() && s[k] == b'/' && forall|j: int| 0 <= j < k ==> (#[trigger] s[j]) != b'/'
}

/// The text before position `k` names a registry host.
spec fn host_like(s: Seq<u8>, k: int) -> bool {
    has_mark(s, k) || s.subrange(0, k) =~= localhost()
}

fn on_registry_bytes(name: &[u8]) -> (result: bool)
    ensures
        result == exists|k: int| #[trigger] first_slash(name@, k) && host_like(name@, k),
        (forall|j: int| 0 <= j < name@.len() ==> (#[trigger] name@[j]) != b'/') ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // ghcr.io/o
    let ghcr: [u8; 9] = [b'g', b'h', b'c', b'r', b'.', b'i', b'o', b'/', b'o'];
    let yes = on_registry_bytes(&ghcr);
    assert(first_slash(ghcr@, 7));
    assert(has_mark(ghcr@, 7)) by { assert(ghcr@[4] == b'.'); }
    assert(yes);
    // localhost:5000/a
    let port: [u8; 16] = [b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't', b':', b'5', b'0', b'0', b'0', b'/', b'a'];
    let yes = on_registry_bytes(&port);
    assert(first_slash(port@, 14));
    assert(has_mark(port@, 14)) by { assert(port@[9] == b':'); }
    assert(yes);
    // localhost/a
    let local: [u8; 11] = [b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't', b'/', b'a'];
    let yes = on_registry_bytes(&local);
    assert(first_slash(local@, 9));
    assert(local@.subrange(0, 9) =~= localhost());
    assert(yes);
    // localhosx/a
    let near: [u8; 11] = [b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b'x', b'/', b'a'];
    let no = on_registry_bytes(&near);
    assert(first_slash(near@, 9));
    assert(near@.subrange(0, 9)[8] != localhost()[8]);
    assert(!no);
    // lib/a.b: the dot is after the first slash
    let lib: [u8; 7] = [b'l', b'i', b'b', b'/', b'a', b'.', b'b'];
    let no = on_registry_bytes(&lib);
    assert(first_slash(lib@, 3));
    assert(!no);
    // a.b without a slash
    let bare: [u8; 3] = [b'a', b'.', b'b'];
    let no = on_registry_bytes(&bare);
    assert(!no);
    // /x: an empty host
    let lead: [u8; 2] = [b'/', b'x'];
    let no = on_registry_bytes(&lead);
    assert(first_slash(lead@, 0));
    assert(!no);
    let empty: [u8; 0] = [];
    let no = on_registry_bytes(&empty);
    assert(!no);
}

}
