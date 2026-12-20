use vstd::prelude::*;

verus! {

/// A byte as the comparison sees it: `\` is `/`, an ASCII capital is its small letter.
spec fn fold(c: u8) -> u8 {
    if c == 92u8 { 47u8 } else if 65 <= c <= 90 { (c + 32) as u8 } else { c }
}

/// `npipe://`, stated apart from production's SCHEME.
spec fn scheme() -> Seq<u8> {
    seq![110u8, 112u8, 105u8, 112u8, 101u8, 58u8, 47u8, 47u8]
}

/// Where the run of slashes (either kind) that starts at i ends.
spec fn skip(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if 0 <= i < s.len() && fold(s[i]) == 47u8 { skip(s, i + 1) } else { i }
}

/// The host starts with npipe:// in any case and with either slash.
spec fn has_scheme(h: Seq<u8>) -> bool {
    h.len() >= 8 && forall|k: int| 0 <= k < 8 ==> fold(#[trigger] h[k]) == scheme()[k]
}

/// h from a and p from b are the same name, ignoring ASCII case and the kind of slash.
spec fn same_name(h: Seq<u8>, a: int, p: Seq<u8>, b: int) -> bool {
    h.len() - a == p.len() - b && forall|k: int| 0 <= k < h.len() - a ==> fold(#[trigger] h[a + k]) == fold(p[b + k])
}

/// The host names the pipe: the scheme, then any slashes, then the pipe's name without its leading slashes.
spec fn names_pipe(h: Seq<u8>, p: Seq<u8>) -> bool {
    has_scheme(h) && same_name(h, skip(h, 8), p, skip(p, 0))
}

/* EXECUTABLE_ITEMS */

fn uses_pipe_bytes(host: &[u8], pipe: &[u8]) -> (result: bool)
    ensures
        result == names_pipe(host@, pipe@),
        result ==> has_scheme(host@),
        result ==> host@.len() - skip(host@, 8) == pipe@.len() - skip(pipe@, 0),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "npipe:////./pipe/ASAGIRI" against "\\.\pipe\asagiri"
    let host: [u8; 24] = [110, 112, 105, 112, 101, 58, 47, 47, 47, 47, 46, 47, 112, 105, 112, 101, 47, 65, 83, 65, 71, 73, 82, 73];
    let pipe: [u8; 16] = [92, 92, 46, 92, 112, 105, 112, 101, 92, 97, 115, 97, 103, 105, 114, 105];
    let r = uses_pipe_bytes(&host, &pipe);
    assert(r) by {
        assert(skip(host@, 10) == 10);
        assert(skip(host@, 8) == 10) by { reveal_with_fuel(skip, 3); }
        assert(skip(pipe@, 2) == 2);
        assert(skip(pipe@, 0) == 2) by { reveal_with_fuel(skip, 3); }
        assert(has_scheme(host@));
        assert(same_name(host@, 10, pipe@, 2));
    }
    // "NPIPE:\\./pipe/asagiri", backslashes in the scheme too
    let upper: [u8; 21] = [78, 80, 73, 80, 69, 58, 92, 92, 46, 47, 112, 105, 112, 101, 47, 97, 115, 97, 103, 105, 114];
    let short: [u8; 13] = [46, 47, 112, 105, 112, 101, 47, 97, 115, 97, 103, 105, 114];
    let r = uses_pipe_bytes(&upper, &short);
    assert(r) by {
        assert(skip(upper@, 8) == 8);
        assert(skip(short@, 0) == 0);
        assert(has_scheme(upper@));
        assert(same_name(upper@, 8, short@, 0));
    }
    // a longer pipe name that starts with the configured one is another pipe
    let longer: [u8; 14] = [110, 112, 105, 112, 101, 58, 47, 47, 97, 115, 97, 103, 105, 120];
    let name: [u8; 5] = [97, 115, 97, 103, 105];
    let r = uses_pipe_bytes(&longer, &name);
    assert(!r) by {
        assert(skip(longer@, 8) == 8);
        assert(skip(name@, 0) == 0);
    }
    // "unix:///x" is not a named pipe
    let unix: [u8; 9] = [117, 110, 105, 120, 58, 47, 47, 47, 120];
    let one: [u8; 1] = [120];
    let r = uses_pipe_bytes(&unix, &one);
    assert(!r) by {
        assert(fold(unix@[0]) != scheme()[0]);
    }
    // the scheme alone names the empty pipe name, and nothing shorter does
    let bare: [u8; 8] = [110, 112, 105, 112, 101, 58, 47, 47];
    let empty: [u8; 0] = [];
    let r = uses_pipe_bytes(&bare, &empty);
    assert(r) by {
        assert(has_scheme(bare@));
    }
    let cut: [u8; 7] = [110, 112, 105, 112, 101, 58, 47];
    let r = uses_pipe_bytes(&cut, &empty);
    assert(!r);
}

}
