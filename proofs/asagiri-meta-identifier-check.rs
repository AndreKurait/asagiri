use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn alnum(b: u8) -> bool {
    (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || (b'0' <= b <= b'9')
}

spec fn sep(b: u8) -> bool {
    b == b'.' || b == b'_' || b == b'-'
}

// ^[A-Za-z0-9]+([._-][A-Za-z0-9]+)*$ : only letters, digits and separators,
// starting and ending with a letter or digit, and never two separators in a row.
spec fn ident(b: Seq<u8>) -> bool {
    b.len() >= 1
        && (forall|i: int| 0 <= i < b.len() ==> alnum(#[trigger] b[i]) || sep(b[i]))
        && alnum(b[0])
        && alnum(b[b.len() - 1])
        && (forall|i: int| 0 <= i && i + 1 < b.len() && sep(#[trigger] b[i]) ==> alnum(b[i + 1]))
}

fn identifier_check(s: &[u8]) -> (result: IdentifierCheck)
    ensures
        s@.len() == 0 ==> result == IdentifierCheck::Empty,
        s@.len() > MAX_IDENTIFIER ==> result == IdentifierCheck::TooLong,
        1 <= s@.len() <= MAX_IDENTIFIER && ident(s@) ==> result == IdentifierCheck::Valid,
        1 <= s@.len() <= MAX_IDENTIFIER && !ident(s@) ==> result == IdentifierCheck::Malformed,
        result == IdentifierCheck::Valid ==> 1 <= s@.len() <= 76 && alnum(s@[0]),
        result == IdentifierCheck::Valid ==> forall|i: int| 0 <= i < s@.len() ==> {
            let b = #[trigger] s@[i];
            b != b'/' && b != 0u8 && b != b' ' && b != b'\\' && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let moby: [u8; 4] = [b'm', b'o', b'b', b'y'];
    let r = identifier_check(&moby);
    assert(r == IdentifierCheck::Valid);
    let k8s: [u8; 6] = [b'k', b'8', b's', b'.', b'i', b'o'];
    let r = identifier_check(&k8s);
    assert(r == IdentifierCheck::Valid);
    let mixed: [u8; 7] = [b'a', b'-', b'b', b'_', b'c', b'.', b'D'];
    let r = identifier_check(&mixed);
    assert(r == IdentifierCheck::Valid);
    let longest = [b'x'; 76];
    let r = identifier_check(&longest);
    assert(r == IdentifierCheck::Valid);
    let too_long = [b'x'; 77];
    let r = identifier_check(&too_long);
    assert(r == IdentifierCheck::TooLong);
    let empty: [u8; 0] = [];
    let r = identifier_check(&empty);
    assert(r == IdentifierCheck::Empty);
    let dot: [u8; 1] = [b'.'];
    let r = identifier_check(&dot);
    assert(r == IdentifierCheck::Malformed);
    let dotdot: [u8; 2] = [b'.', b'.'];
    let r = identifier_check(&dotdot);
    assert(r == IdentifierCheck::Malformed);
    let path: [u8; 3] = [b'a', b'/', b'b'];
    let r = identifier_check(&path);
    assert(!alnum(path@[1]) && !sep(path@[1]));
    assert(r == IdentifierCheck::Malformed);
    let doubled: [u8; 4] = [b'a', b'-', b'-', b'b'];
    let r = identifier_check(&doubled);
    assert(sep(doubled@[1]) && !alnum(doubled@[2]));
    assert(r == IdentifierCheck::Malformed);
    let trailing: [u8; 2] = [b'a', b'-'];
    let r = identifier_check(&trailing);
    assert(r == IdentifierCheck::Malformed);
    let leading: [u8; 2] = [b'_', b'a'];
    let r = identifier_check(&leading);
    assert(r == IdentifierCheck::Malformed);
    let accent: [u8; 2] = [0xc3u8, 0xa9u8];
    let r = identifier_check(&accent);
    assert(r == IdentifierCheck::Malformed);
}

}
