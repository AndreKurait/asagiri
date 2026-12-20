// The runner inserts the production body of crates/asagiri/src/share/request_line_fields.rs,
// adding only the loop invariants and proof steps from asagiri-share-request-line-fields-*.txt.
use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// CR or LF.
spec fn is_term(c: u8) -> bool { c == 10 || c == 13 }
/// A-Z.
spec fn is_upper(c: u8) -> bool { 65 <= c <= 90 }
/// `HTTP/`
spec fn http_slash() -> Seq<u8> { seq![72u8, 84, 84, 80, 47] }

/// The line ends at e, the first CR or LF, which lies in the first 8192 bytes;
/// m and p are its only spaces, so the line is exactly three fields; the method
/// before m is 1 to 16 letters A-Z and the version after p starts with `HTTP/`.
spec fn fields(b: Seq<u8>, e: int, m: int, p: int) -> bool {
    &&& 0 <= m < p < e < b.len() && e < 8192
    &&& is_term(b[e])
    &&& forall|i: int| 0 <= i < e ==> !is_term(#[trigger] b[i])
    &&& b[m] == 32 && b[p] == 32
    &&& forall|i: int| 0 <= i < e && i != m && i != p ==> #[trigger] b[i] != 32
    &&& 1 <= m <= 16
    &&& forall|i: int| 0 <= i < m ==> is_upper(#[trigger] b[i])
    &&& e - p > 5
    &&& b.subrange(p + 1, p + 6) =~= http_slash()
}

/// Everything in fields except the method's letters.
spec fn fields_but_method(b: Seq<u8>, e: int, m: int, p: int) -> bool {
    &&& 0 <= m < p < e < b.len() && e < 8192
    &&& is_term(b[e])
    &&& forall|i: int| 0 <= i < e ==> !is_term(#[trigger] b[i])
    &&& b[m] == 32 && b[p] == 32
    &&& forall|i: int| 0 <= i < e && i != m && i != p ==> #[trigger] b[i] != 32
    &&& 1 <= m <= 16
    &&& e - p > 5
    &&& b.subrange(p + 1, p + 6) =~= http_slash()
}

/// The end and the two spaces are the first terminator and the first two spaces, so only one triple fits.
proof fn lemma_unique(b: Seq<u8>, e: int, m: int, p: int, e2: int, m2: int, p2: int)
    requires
        0 <= m < p < e < b.len(), is_term(b[e]), forall|i: int| 0 <= i < e ==> !is_term(#[trigger] b[i]),
        b[m] == 32, b[p] == 32, forall|i: int| 0 <= i < e && i != m && i != p ==> #[trigger] b[i] != 32,
        0 <= m2 < p2 < e2 < b.len(), is_term(b[e2]), forall|i: int| 0 <= i < e2 ==> !is_term(#[trigger] b[i]),
        b[m2] == 32, b[p2] == 32, forall|i: int| 0 <= i < e2 && i != m2 && i != p2 ==> #[trigger] b[i] != 32,
    ensures e == e2, m == m2, p == p2,
{
    if e < e2 { assert(!is_term(b[e])); }
    if e2 < e { assert(!is_term(b[e2])); }
    assert(b[m2] == 32 && b[p2] == 32);
}

fn request_line_fields(b: &[u8]) -> (result: Option<(usize, usize, usize)>)
    ensures
        result matches Some((e, m, p)) ==> fields(b@, e as int, m as int, p as int),
        result is None ==> forall|e: int, m: int, p: int| !fields(b@, e, m, p),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // GET / HTTP/1.1\r\n
    let get: [u8; 16] = [71, 69, 84, 32, 47, 32, 72, 84, 84, 80, 47, 49, 46, 49, 13, 10];
    let r = request_line_fields(&get);
    assert(get@.subrange(6, 11) =~= http_slash());
    assert(fields(get@, 14, 3, 5));
    assert(r == Some((14usize, 3usize, 5usize))) by {
        if let Some((e, m, p)) = r { lemma_unique(get@, e as int, m as int, p as int, 14, 3, 5); }
    }
    // GET  HTTP/1\n: an empty path
    let empty_path: [u8; 12] = [71, 69, 84, 32, 32, 72, 84, 84, 80, 47, 49, 10];
    let r = request_line_fields(&empty_path);
    assert(empty_path@.subrange(5, 10) =~= http_slash());
    assert(fields(empty_path@, 11, 3, 4));
    assert(r is Some);
    // get / HTTP/1.1\r: a lowercase method
    let lower: [u8; 15] = [103, 101, 116, 32, 47, 32, 72, 84, 84, 80, 47, 49, 46, 49, 13];
    let r = request_line_fields(&lower);
    assert(r is None);
    // GET /\r\n: two fields
    let two: [u8; 7] = [71, 69, 84, 32, 47, 13, 10];
    let r = request_line_fields(&two);
    assert(r is None);
    // GET / HTTP/1.1: no line end yet
    let open: [u8; 14] = [71, 69, 84, 32, 47, 32, 72, 84, 84, 80, 47, 49, 46, 49];
    let r = request_line_fields(&open);
    assert(!is_term(open@[13]));
    assert(r is None);
    // G / H / HTTP/\n: four fields
    let four: [u8; 13] = [71, 32, 47, 32, 72, 32, 72, 84, 84, 80, 47, 49, 10];
    let r = request_line_fields(&four);
    assert(four@[5] == 32);
    assert(r is None);
    // ABCDEFGHIJKLMNOPQ / HTTP/\n: a 17-letter method
    let long: [u8; 27] = [65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 32, 47, 32, 72, 84, 84, 80, 47, 49, 10];
    let r = request_line_fields(&long);
    assert(r is None);
    // GET / HTTP\n: a version without the slash
    let short_version: [u8; 11] = [71, 69, 84, 32, 47, 32, 72, 84, 84, 80, 10];
    let r = request_line_fields(&short_version);
    assert(r is None);
    // the empty input
    let nothing: [u8; 0] = [];
    let r = request_line_fields(&nothing);
    assert(r is None);
}

}
