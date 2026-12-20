use vstd::prelude::*;

verus! {

/// The bytes of https://github.com/AndreKurait/asagiri/releases/, stated apart from production's RELEASES.
spec fn releases() -> Seq<u8> {
    seq![b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'g', b'i', b't', b'h', b'u', b'b', b'.', b'c', b'o', b'm', b'/', b'A', b'n', b'd', b'r', b'e', b'K', b'u', b'r', b'a', b'i', b't', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'/', b'r', b'e', b'l', b'e', b'a', b's', b'e', b's', b'/']
}

/// A byte the rest may hold: an ASCII letter or digit, or one of - . _ ~ / #.
spec fn allowed(b: u8) -> bool {
    (b'a' <= b && b <= b'z') || (b'A' <= b && b <= b'Z') || (b'0' <= b && b <= b'9')
        || b == b'-' || b == b'.' || b == b'_' || b == b'~' || b == b'/' || b == b'#'
}

spec fn has_prefix(s: Seq<u8>) -> bool {
    s.len() >= 48 && forall|j: int| 0 <= j < 48 ==> #[trigger] s[j] == releases()[j]
}

spec fn rest_allowed(s: Seq<u8>) -> bool {
    forall|j: int| 48 <= j < s.len() ==> allowed(#[trigger] s[j])
}

spec fn no_double_dot(s: Seq<u8>) -> bool {
    forall|j: int| 48 <= j && j + 1 < s.len() ==> !(#[trigger] s[j] == b'.' && s[j + 1] == b'.')
}

spec fn notes_ok(s: Seq<u8>) -> bool {
    has_prefix(s) && rest_allowed(s) && no_double_dot(s)
}

/* EXECUTABLE_ITEMS */

fn notes_url_bytes_ok(url: &[u8]) -> (result: bool)
    ensures
        result == notes_ok(url@),
        result ==> has_prefix(url@),
        result ==> rest_allowed(url@),
        result ==> no_double_dot(url@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let exact: [u8; 48] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'g', b'i', b't', b'h', b'u', b'b', b'.', b'c', b'o', b'm', b'/', b'A', b'n', b'd', b'r', b'e', b'K', b'u', b'r', b'a', b'i', b't', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'/', b'r', b'e', b'l', b'e', b'a', b's', b'e', b's', b'/'];
    assert(exact@ =~= releases());
    let ok = notes_url_bytes_ok(&exact);
    assert(ok);
    let tag: [u8; 52] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'g', b'i', b't', b'h', b'u', b'b', b'.', b'c', b'o', b'm', b'/', b'A', b'n', b'd', b'r', b'e', b'K', b'u', b'r', b'a', b'i', b't', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'/', b'r', b'e', b'l', b'e', b'a', b's', b'e', b's', b'/', b't', b'a', b'g', b'/'];
    assert(tag@.subrange(0, 48) =~= releases());
    assert(allowed(tag@[48]) && allowed(tag@[49]) && allowed(tag@[50]) && allowed(tag@[51]));
    assert(rest_allowed(tag@));
    assert(no_double_dot(tag@));
    let ok = notes_url_bytes_ok(&tag);
    assert(ok);
    let query: [u8; 50] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'g', b'i', b't', b'h', b'u', b'b', b'.', b'c', b'o', b'm', b'/', b'A', b'n', b'd', b'r', b'e', b'K', b'u', b'r', b'a', b'i', b't', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'/', b'r', b'e', b'l', b'e', b'a', b's', b'e', b's', b'/', b'x', b'?'];
    let refused = notes_url_bytes_ok(&query);
    assert(!allowed(query@[49]));
    assert(!refused);
    let dots: [u8; 51] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'g', b'i', b't', b'h', b'u', b'b', b'.', b'c', b'o', b'm', b'/', b'A', b'n', b'd', b'r', b'e', b'K', b'u', b'r', b'a', b'i', b't', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'/', b'r', b'e', b'l', b'e', b'a', b's', b'e', b's', b'/', b'a', b'.', b'.'];
    let refused = notes_url_bytes_ok(&dots);
    assert(dots@[49] == b'.' && dots@[50] == b'.');
    assert(!refused);
    let plain: [u8; 47] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'g', b'i', b't', b'h', b'u', b'b', b'.', b'c', b'o', b'm', b'/', b'A', b'n', b'd', b'r', b'e', b'K', b'u', b'r', b'a', b'i', b't', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'/', b'r', b'e', b'l', b'e', b'a', b's', b'e', b's', b'/'];
    let refused = notes_url_bytes_ok(&plain);
    assert(!refused);
    let empty: [u8; 0] = [];
    let refused = notes_url_bytes_ok(&empty);
    assert(!refused);
    let sibling: [u8; 54] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'g', b'i', b't', b'h', b'u', b'b', b'.', b'c', b'o', b'm', b'/', b'A', b'n', b'd', b'r', b'e', b'K', b'u', b'r', b'a', b'i', b't', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'o', b't', b'h', b'e', b'r', b'/', b'r', b'e', b'l', b'e', b'a', b's', b'e', b's', b'/'];
    let refused = notes_url_bytes_ok(&sibling);
    assert(sibling@[38] != releases()[38]);
    assert(!refused);
}

}
