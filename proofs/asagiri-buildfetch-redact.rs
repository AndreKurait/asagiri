use vstd::prelude::*;

verus! {

pub open spec fn sep_at(u: Seq<u8>, i: int) -> bool {
    0 <= i && i + 3 <= u.len() && u[i] == b':' && u[i + 1] == b'/' && u[i + 2] == b'/'
}

pub open spec fn ends_authority(b: u8) -> bool {
    b == b'/' || b == b'?' || b == b'#'
}

// The first `://` at i or after, or -1.
pub open spec fn find_sep(u: Seq<u8>, i: int) -> int
    decreases u.len() - i,
{
    if i < 0 || i + 3 > u.len() { -1 } else if sep_at(u, i) { i } else { find_sep(u, i + 1) }
}

// The first `/`, `?` or `#` at j or after, or the end.
pub open spec fn find_end(u: Seq<u8>, j: int) -> int
    decreases u.len() - j,
{
    if j < 0 || j >= u.len() { u.len() as int } else if ends_authority(u[j]) { j } else { find_end(u, j + 1) }
}

// The last `@` in [lo, hi), or -1.
pub open spec fn find_last_at(u: Seq<u8>, lo: int, hi: int) -> int
    decreases hi - lo,
{
    if hi <= lo { -1 } else if u[hi - 1] == b'@' { hi - 1 } else { find_last_at(u, lo, hi - 1) }
}

// The first `:` in [c, hi), or -1.
pub open spec fn find_colon(u: Seq<u8>, c: int, hi: int) -> int
    decreases hi - c,
{
    if c >= hi { -1 } else if u[c] == b':' { c } else { find_colon(u, c + 1, hi) }
}

// What Go's url.Redacted replaces: the password's byte range.
pub open spec fn span(u: Seq<u8>) -> Option<(int, int)> {
    let s = find_sep(u, 0);
    if s < 0 {
        None
    } else {
        let e = find_end(u, s + 3);
        let t = find_last_at(u, s + 3, e);
        if t < 0 {
            None
        } else {
            let c = find_colon(u, s + 3, t);
            if c < 0 { None } else { Some((c + 1, t)) }
        }
    }
}

proof fn lemma_find_end_bounds(u: Seq<u8>, j: int)
    requires 0 <= j <= u.len(),
    ensures
        j <= find_end(u, j) <= u.len(),
        forall|k: int| j <= k < find_end(u, j) ==> !ends_authority(#[trigger] u[k]),
    decreases u.len() - j,
{
    if j < u.len() && !ends_authority(u[j]) {
        lemma_find_end_bounds(u, j + 1);
    }
}

proof fn lemma_find_last_at_bounds(u: Seq<u8>, lo: int, hi: int)
    ensures
        find_last_at(u, lo, hi) == -1 || (lo <= find_last_at(u, lo, hi) < hi && u[find_last_at(u, lo, hi)] == b'@'),
    decreases hi - lo,
{
    if hi > lo && u[hi - 1] != b'@' {
        lemma_find_last_at_bounds(u, lo, hi - 1);
    }
}

proof fn lemma_find_colon_bounds(u: Seq<u8>, c: int, hi: int)
    ensures
        find_colon(u, c, hi) == -1 || (c <= find_colon(u, c, hi) < hi && u[find_colon(u, c, hi)] == b':'),
    decreases hi - c,
{
    if c < hi && u[c] != b':' {
        lemma_find_colon_bounds(u, c + 1, hi);
    }
}

proof fn lemma_find_sep_bounds(u: Seq<u8>, i: int)
    requires 0 <= i,
    ensures
        find_sep(u, i) == -1 || (i <= find_sep(u, i) && sep_at(u, find_sep(u, i))),
    decreases u.len() - i,
{
    if i + 3 <= u.len() && !sep_at(u, i) {
        lemma_find_sep_bounds(u, i + 1);
    }
}

fn password_span(url: &[u8]) -> (result: Option<(usize, usize)>)
    ensures
        match result {
            Some((from, to)) => span(url@) == Some((from as int, to as int)),
            None => span(url@) is None,
        },
        match result {
            Some((from, to)) => 0 < from <= to < url@.len() && url@[from - 1] == b':' && url@[to as int] == b'@',
            None => true,
        },
        match result {
            Some((from, to)) => forall|k: int| from <= k < to ==> !ends_authority(#[trigger] url@[k]),
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    // https://u:pw@h:1/x?y
    let pw: [u8; 20] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'u', b':', b'p', b'w', b'@', b'h', b':', b'1', b'/', b'x', b'?', b'y'];
    let r = password_span(&pw);
    proof {
        reveal_with_fuel(find_sep, 7);
        reveal_with_fuel(find_end, 10);
        reveal_with_fuel(find_last_at, 6);
        reveal_with_fuel(find_colon, 3);
    }
    assert(span(pw@) == Some((10int, 12int)));
    assert(r == Some((10usize, 12usize)));
    // https://u@h/x
    let user: [u8; 13] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'u', b'@', b'h', b'/', b'x'];
    let r = password_span(&user);
    proof {
        reveal_with_fuel(find_sep, 7);
        reveal_with_fuel(find_end, 5);
        reveal_with_fuel(find_last_at, 4);
        reveal_with_fuel(find_colon, 3);
    }
    assert(span(user@) is None);
    assert(r is None);
    // http://h/a@b
    let path_at: [u8; 12] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'h', b'/', b'a', b'@', b'b'];
    let r = password_span(&path_at);
    proof {
        reveal_with_fuel(find_sep, 6);
        reveal_with_fuel(find_end, 3);
        reveal_with_fuel(find_last_at, 3);
    }
    assert(span(path_at@) is None);
    assert(r is None);
    // https://u:@h: an empty password is still replaced
    let empty: [u8; 12] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'u', b':', b'@', b'h'];
    let r = password_span(&empty);
    proof {
        reveal_with_fuel(find_sep, 7);
        reveal_with_fuel(find_end, 6);
        reveal_with_fuel(find_last_at, 3);
        reveal_with_fuel(find_colon, 3);
    }
    assert(span(empty@) == Some((10int, 10int)));
    assert(r == Some((10usize, 10usize)));
    // no scheme separator
    let bare: [u8; 2] = [b':', b'/'];
    let r = password_span(&bare);
    assert(r is None);
}

}
