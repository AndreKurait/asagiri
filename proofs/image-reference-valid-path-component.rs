use vstd::prelude::*;

verus! {

// A byte Docker allows inside a path component's words: a-z or 0-9.
spec fn alnum(b: u8) -> bool {
    (b'a' <= b <= b'z') || (b'0' <= b <= b'9')
}

// A byte that may join two words: '.', '_' or '-'.
spec fn separator(b: u8) -> bool {
    b == b'.' || b == b'_' || b == b'-'
}

// Docker's pathComponent `[a-z0-9]+((\.|_|__|-+)[a-z0-9]+)*`, stated over the
// bytes: it starts and ends with a word byte, every other byte is a separator,
// two neighbouring separators are the same byte and not '.', and no three '_'
// follow each other. So each maximal separator run is ".", "_", "__" or "-"+.
spec fn path_component(s: Seq<u8>) -> bool {
    &&& s.len() > 0
    &&& alnum(s[0])
    &&& alnum(s[s.len() - 1])
    &&& forall|i: int| 0 <= i < s.len() && !alnum(#[trigger] s[i]) ==> separator(s[i])
    &&& forall|i: int| 0 <= i < s.len() - 1 && !alnum(#[trigger] s[i]) && !alnum(s[i + 1]) ==> s[i + 1] == s[i] && s[i] != b'.'
    &&& forall|i: int| 0 <= i < s.len() - 2 && #[trigger] s[i] == b'_' && s[i + 1] == b'_' ==> s[i + 2] != b'_'
}

fn valid_path_component(s: &[u8]) -> (result: bool)
    ensures
        result == path_component(s@),
        s@.len() == 0 ==> !result,
        result ==> forall|i: int| 0 <= i < s@.len() ==> alnum(#[trigger] s@[i]) || separator(s@[i]),
        result ==> forall|i: int| 0 <= i < s@.len() - 1 ==> !(#[trigger] s@[i] == b'.' && s@[i + 1] == b'.'),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let one: [u8; 1] = [b'a'];
    let ok = valid_path_component(&one);
    assert(ok);
    let dot: [u8; 3] = [b'a', b'.', b'b'];
    let ok = valid_path_component(&dot);
    assert(ok);
    let two: [u8; 4] = [b'a', b'_', b'_', b'0'];
    let ok = valid_path_component(&two);
    assert(ok);
    let dashes: [u8; 5] = [b'9', b'-', b'-', b'-', b'z'];
    let ok = valid_path_component(&dashes);
    assert(ok);
    let empty: [u8; 0] = [];
    let refused = valid_path_component(&empty);
    assert(!refused);
    let dots: [u8; 4] = [b'a', b'.', b'.', b'b'];
    assert(!alnum(dots@[1]) && !alnum(dots@[2]) && dots@[1] == b'.');
    let refused = valid_path_component(&dots);
    assert(!refused);
    let three: [u8; 5] = [b'a', b'_', b'_', b'_', b'b'];
    assert(three@[1] == b'_' && three@[2] == b'_' && three@[3] == b'_');
    let refused = valid_path_component(&three);
    assert(!refused);
    let mixed: [u8; 4] = [b'a', b'_', b'.', b'b'];
    assert(!alnum(mixed@[1]) && !alnum(mixed@[2]) && mixed@[2] != mixed@[1]);
    let refused = valid_path_component(&mixed);
    assert(!refused);
    let lead: [u8; 2] = [b'-', b'a'];
    let refused = valid_path_component(&lead);
    assert(!refused);
    let trail: [u8; 2] = [b'a', b'-'];
    let refused = valid_path_component(&trail);
    assert(!refused);
    let upper: [u8; 1] = [b'A'];
    let refused = valid_path_component(&upper);
    assert(!refused);
    let quote: [u8; 3] = [b'a', b'"', b'b'];
    assert(!alnum(quote@[1]) && !separator(quote@[1]));
    let refused = valid_path_component(&quote);
    assert(!refused);
    let utf8: [u8; 4] = [b'a', 0xc3u8, 0xa9u8, b'b'];
    assert(!alnum(utf8@[1]) && !separator(utf8@[1]));
    let refused = valid_path_component(&utf8);
    assert(!refused);
}

}
