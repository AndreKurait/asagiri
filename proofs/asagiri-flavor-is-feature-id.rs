use vstd::prelude::*;

verus! {

// A byte a feature id may hold: an ASCII lowercase letter or digit.
spec fn feature_byte(b: u8) -> bool {
    (b'a' <= b <= b'z') || (b'0' <= b <= b'9')
}

// A feature id: non-empty, every byte a lowercase letter or digit.
spec fn feature_id(f: Seq<u8>) -> bool {
    f.len() > 0 && forall|i: int| 0 <= i < f.len() ==> feature_byte(#[trigger] f[i])
}

fn is_feature_id(f: &[u8]) -> (result: bool)
    ensures
        result == feature_id(f@),
        f@.len() == 0 ==> !result,
        (exists|i: int| 0 <= i < f@.len() && !feature_byte(#[trigger] f@[i])) ==> !result,
        result ==> forall|i: int| 0 <= i < f@.len() ==> {
            let b = #[trigger] f@[i];
            b != b'.' && b != b'/' && b != b'\\' && b != b'-' && b != 0u8 && !(b'A' <= b <= b'Z') && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let builds: [u8; 6] = [b'b', b'u', b'i', b'l', b'd', b's'];
    let r = is_feature_id(&builds);
    assert(r);
    let edges: [u8; 4] = [b'a', b'z', b'0', b'9'];
    let r = is_feature_id(&edges);
    assert(r);
    let empty: [u8; 0] = [];
    let r = is_feature_id(&empty);
    assert(!r);
    let upper: [u8; 6] = [b'B', b'u', b'i', b'l', b'd', b's'];
    assert(upper@[0] == b'B');
    let r = is_feature_id(&upper);
    assert(!r);
    let dot: [u8; 3] = [b'a', b'.', b'b'];
    assert(dot@[1] == b'.');
    let r = is_feature_id(&dot);
    assert(!r);
    let dash: [u8; 3] = [b'a', b'-', b'b'];
    assert(dash@[1] == b'-');
    let r = is_feature_id(&dash);
    assert(!r);
    let last_slash: [u8; 2] = [b'a', b'/'];
    assert(last_slash@[1] == b'/');
    let r = is_feature_id(&last_slash);
    assert(!r);
    // Just outside each range: '`' before 'a', '{' after 'z', ':' after '9'.
    let backtick: [u8; 1] = [b'`'];
    assert(backtick@[0] == b'`');
    let r = is_feature_id(&backtick);
    assert(!r);
    let brace: [u8; 1] = [b'{'];
    assert(brace@[0] == b'{');
    let r = is_feature_id(&brace);
    assert(!r);
    let colon: [u8; 1] = [b':'];
    assert(colon@[0] == b':');
    let r = is_feature_id(&colon);
    assert(!r);
}

}
