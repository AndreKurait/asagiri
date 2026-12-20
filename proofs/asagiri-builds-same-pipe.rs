use vstd::prelude::*;

verus! {

/// A byte with a backslash read as a slash and an ASCII capital lowered.
pub open spec fn norm(b: u8) -> u8 {
    if b == 92u8 { 47u8 } else if 65u8 <= b && b <= 90u8 { (b + 32) as u8 } else { b }
}

/// `npipe://`
pub open spec fn npipe_scheme() -> Seq<u8> {
    seq![110u8, 112u8, 105u8, 112u8, 101u8, 58u8, 47u8, 47u8]
}

/// The host starts with `npipe://` once normalised.
pub open spec fn is_pipe(s: Seq<u8>) -> bool {
    s.len() >= 8 && forall|k: int| 0 <= k < 8 ==> norm(#[trigger] s[k]) == npipe_scheme()[k]
}

/// The first index from i on whose byte is not a slash once normalised.
pub open spec fn skip(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if 0 <= i < s.len() && norm(s[i]) == 47u8 { skip(s, i + 1) } else { i }
}

/// The normalised pipe after `npipe://` and the slashes that follow it.
pub open spec fn path(s: Seq<u8>) -> Seq<u8> {
    Seq::new((s.len() - skip(s, 8)) as nat, |k: int| norm(s[skip(s, 8) + k]))
}

fn same_pipe_bytes(host: &[u8], endpoint: &[u8]) -> (result: bool)
    ensures
        result == (is_pipe(host@) && is_pipe(endpoint@) && path(host@) == path(endpoint@)),
        !is_pipe(host@) ==> !result,
        !is_pipe(endpoint@) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // npipe://./p/a and npipe:////./p/a are one pipe
    let short: [u8; 13] = [b'n', b'p', b'i', b'p', b'e', b':', b'/', b'/', b'.', b'/', b'p', b'/', b'a'];
    let long: [u8; 15] = [b'n', b'p', b'i', b'p', b'e', b':', b'/', b'/', b'/', b'/', b'.', b'/', b'p', b'/', b'a'];
    let r = same_pipe_bytes(&short, &long);
    assert(r) by {
        reveal_with_fuel(skip, 4);
        assert(path(short@) =~= path(long@));
    }
    // NPIPE:\\.\P\A is the same pipe too
    let upper: [u8; 13] = [b'N', b'P', b'I', b'P', b'E', b':', b'\\', b'\\', b'.', b'\\', b'P', b'\\', b'A'];
    let r = same_pipe_bytes(&upper, &long);
    assert(r) by {
        reveal_with_fuel(skip, 4);
        assert(path(upper@) =~= path(long@));
    }
    // another pipe name
    let other: [u8; 13] = [b'n', b'p', b'i', b'p', b'e', b':', b'/', b'/', b'.', b'/', b'p', b'/', b'b'];
    let r = same_pipe_bytes(&other, &long);
    assert(!r) by {
        reveal_with_fuel(skip, 4);
        assert(path(other@)[4] != path(long@)[4]);
    }
    // a unix socket, an empty host, a scheme one byte short
    let unix: [u8; 9] = [b'u', b'n', b'i', b'x', b':', b'/', b'/', b'/', b's'];
    let r = same_pipe_bytes(&unix, &long);
    assert(!r);
    let empty: [u8; 0] = [];
    let r = same_pipe_bytes(&empty, &long);
    assert(!r);
    let bare: [u8; 7] = [b'n', b'p', b'i', b'p', b'e', b':', b'/'];
    let r = same_pipe_bytes(&long, &bare);
    assert(!r);
}

}
