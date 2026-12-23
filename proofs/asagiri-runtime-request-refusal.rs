use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Bytes that would end the request line or split the path: every control
// byte (CR, LF, tab, NUL, ...), space and DEL.
spec fn breaks_path(b: u8) -> bool {
    b <= b' ' || b == 0x7f
}

spec fn path_ok(p: Seq<u8>) -> bool {
    p.len() > 0 && p[0] == b'/' && forall|i: int| 0 <= i < p.len() ==> !breaks_path(#[trigger] p[i])
}

spec fn method_ok(m: Seq<u8>) -> bool {
    m =~= seq![b'G', b'E', b'T']
    || m =~= seq![b'H', b'E', b'A', b'D']
    || m =~= seq![b'P', b'O', b'S', b'T']
    || m =~= seq![b'P', b'U', b'T']
    || m =~= seq![b'P', b'A', b'T', b'C', b'H']
    || m =~= seq![b'D', b'E', b'L', b'E', b'T', b'E']
}

spec fn body_ok(body_len: Option<usize>) -> bool {
    match body_len {
        Some(len) => len <= HTTP_MAX_BYTES,
        None => true,
    }
}

proof fn lemma_limit()
    ensures HTTP_MAX_BYTES == 10 * 1024 * 1024,
{
    assert((10usize << 20usize) == 10485760usize) by (bit_vector);
}

fn request_refusal(path: &[u8], method: &[u8], body_len: Option<usize>) -> (result: Option<Refusal>)
    ensures
        !path_ok(path@) ==> result == Some(Refusal::Path),
        path_ok(path@) && !method_ok(method@) ==> result == Some(Refusal::Method),
        path_ok(path@) && method_ok(method@) && !body_ok(body_len) ==> result == Some(Refusal::BodySize),
        result == None::<Refusal> <==> (path_ok(path@) && method_ok(method@) && body_ok(body_len)),
        // An accepted path begins with '/', so it extends the authority instead of replacing it.
        result == None::<Refusal> ==> path@.len() > 0 && path@[0] == b'/',
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof { lemma_limit(); }
    let get: [u8; 3] = [b'G', b'E', b'T'];
    let root: [u8; 1] = [b'/'];
    assert(path_ok(root@));
    assert(method_ok(get@));
    let r = request_refusal(&root, &get, None);
    assert(r == None::<Refusal>);
    let r = request_refusal(&root, &get, Some(10485760));
    assert(r == None::<Refusal>);
    let r = request_refusal(&root, &get, Some(10485761));
    assert(r == Some(Refusal::BodySize));
    let r = request_refusal(&root, &get, Some(usize::MAX));
    assert(r == Some(Refusal::BodySize));
    let relative: [u8; 1] = [b'a'];
    let r = request_refusal(&relative, &get, None);
    assert(r == Some(Refusal::Path));
    let empty: [u8; 0] = [];
    let r = request_refusal(&empty, &get, None);
    assert(r == Some(Refusal::Path));
    let split: [u8; 4] = [b'/', b'a', b'\r', b'\n'];
    assert(breaks_path(split@[2]));
    let r = request_refusal(&split, &get, None);
    assert(r == Some(Refusal::Path));
    let spaced: [u8; 3] = [b'/', b' ', b'H'];
    assert(breaks_path(spaced@[1]));
    let r = request_refusal(&spaced, &get, None);
    assert(r == Some(Refusal::Path));
    let lf: [u8; 2] = [b'/', b'\n'];
    assert(breaks_path(lf@[1]));
    let r = request_refusal(&lf, &get, Some(usize::MAX));
    assert(r == Some(Refusal::Path));
    let tab: [u8; 4] = [b'/', b'a', b'\t', b'b'];
    assert(breaks_path(tab@[2]));
    let r = request_refusal(&tab, &get, None);
    assert(r == Some(Refusal::Path));
    let nul: [u8; 4] = [b'/', b'a', 0u8, b'b'];
    assert(breaks_path(nul@[2]));
    let r = request_refusal(&nul, &get, None);
    assert(r == Some(Refusal::Path));
    let del: [u8; 2] = [b'/', 0x7fu8];
    assert(breaks_path(del@[1]));
    let r = request_refusal(&del, &get, None);
    assert(r == Some(Refusal::Path));
    let printable: [u8; 3] = [b'/', b'!', b'~'];
    assert(path_ok(printable@));
    let r = request_refusal(&printable, &get, None);
    assert(r == None::<Refusal>);
    let trace: [u8; 5] = [b'T', b'R', b'A', b'C', b'E'];
    assert(!method_ok(trace@));
    let r = request_refusal(&root, &trace, Some(usize::MAX));
    assert(r == Some(Refusal::Method));
    let lower: [u8; 3] = [b'g', b'e', b't'];
    assert(!method_ok(lower@));
    let r = request_refusal(&root, &lower, None);
    assert(r == Some(Refusal::Method));
    let delete: [u8; 6] = [b'D', b'E', b'L', b'E', b'T', b'E'];
    assert(method_ok(delete@));
    let r = request_refusal(&root, &delete, None);
    assert(r == None::<Refusal>);
    let patch: [u8; 5] = [b'P', b'A', b'T', b'C', b'H'];
    assert(method_ok(patch@));
    let r = request_refusal(&root, &patch, Some(0));
    assert(r == None::<Refusal>);
}

}
