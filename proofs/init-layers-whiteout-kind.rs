use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The four bytes ".wh." every whiteout name starts with.
spec fn wh() -> Seq<u8> {
    seq![b'.', b'w', b'h', b'.']
}

// What follows ".wh." in the opaque marker ".wh..wh..opq".
spec fn opq() -> Seq<u8> {
    seq![b'.', b'w', b'h', b'.', b'.', b'o', b'p', b'q']
}

// Starts with ".wh." (what `strip_prefix(b".wh.")` accepts).
spec fn is_whiteout(name: Seq<u8>) -> bool {
    name.len() >= 4 && forall|i: int| 0 <= i < 4 ==> #[trigger] name[i] == wh()[i]
}

// The hidden name (what follows ".wh.") is "", "." or "..": at most two
// bytes, every one a dot. Such a name is the directory itself or its parent.
spec fn dot_name(name: Seq<u8>) -> bool {
    name.len() <= 6 && forall|i: int| 4 <= i < name.len() ==> #[trigger] name[i] == b'.'
}

// The hidden name is exactly ".wh..opq".
spec fn opaque_marker(name: Seq<u8>) -> bool {
    name.len() == 12 && forall|i: int| 4 <= i < 12 ==> #[trigger] name[i] == opq()[i - 4]
}

spec fn kind(name: Seq<u8>) -> Whiteout {
    if !is_whiteout(name) {
        Whiteout::Plain
    } else if dot_name(name) {
        Whiteout::Escapes
    } else if opaque_marker(name) {
        Whiteout::Opaque
    } else {
        Whiteout::Hide
    }
}

fn whiteout_kind(name: &[u8]) -> (result: Whiteout)
    ensures
        result == kind(name@),
        (result == Whiteout::Plain) == !is_whiteout(name@),
        result == Whiteout::Hide ==> name@.len() > 4 && is_whiteout(name@) && !dot_name(name@) && !opaque_marker(name@),
        result == Whiteout::Escapes ==> 4 <= name@.len() <= 6,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = whiteout_kind(&empty);
    assert(r == Whiteout::Plain);
    // ".wh": too short to be one.
    let short: [u8; 3] = [b'.', b'w', b'h'];
    let r = whiteout_kind(&short);
    assert(r == Whiteout::Plain);
    // ".WH.x": case matters.
    let upper: [u8; 5] = [b'.', b'W', b'H', b'.', b'x'];
    let r = whiteout_kind(&upper);
    proof { assert(upper@[1] != wh()[1]); }
    assert(r == Whiteout::Plain);
    let bare: [u8; 4] = [b'.', b'w', b'h', b'.'];
    let r = whiteout_kind(&bare);
    proof { assert(bare@.subrange(0, 4) =~= wh()); }
    assert(r == Whiteout::Escapes);
    let dot: [u8; 5] = [b'.', b'w', b'h', b'.', b'.'];
    let r = whiteout_kind(&dot);
    proof { assert(dot@.subrange(0, 4) =~= wh()); }
    assert(r == Whiteout::Escapes);
    let dotdot: [u8; 6] = [b'.', b'w', b'h', b'.', b'.', b'.'];
    let r = whiteout_kind(&dotdot);
    proof { assert(dotdot@.subrange(0, 4) =~= wh()); }
    assert(r == Whiteout::Escapes);
    // ".wh....": three dots are a plain (odd) name.
    let three: [u8; 7] = [b'.', b'w', b'h', b'.', b'.', b'.', b'.'];
    let r = whiteout_kind(&three);
    proof { assert(three@.subrange(0, 4) =~= wh()); assert(three@[6] == b'.'); }
    assert(r == Whiteout::Hide);
    let opaque: [u8; 12] = [b'.', b'w', b'h', b'.', b'.', b'w', b'h', b'.', b'.', b'o', b'p', b'q'];
    let r = whiteout_kind(&opaque);
    proof { assert(opaque@.subrange(0, 4) =~= wh()); assert(opaque@.subrange(4, 12) =~= opq()); }
    assert(r == Whiteout::Opaque);
    // ".wh..wh..opqx": one byte longer hides that name.
    let longer: [u8; 13] = [b'.', b'w', b'h', b'.', b'.', b'w', b'h', b'.', b'.', b'o', b'p', b'q', b'x'];
    let r = whiteout_kind(&longer);
    proof { assert(longer@.subrange(0, 4) =~= wh());  }
    assert(r == Whiteout::Hide);
    // ".wh.a": hides "a".
    let one: [u8; 5] = [b'.', b'w', b'h', b'.', b'a'];
    let r = whiteout_kind(&one);
    proof { assert(one@.subrange(0, 4) =~= wh()); assert(one@[4] == b'a'); }
    assert(r == Whiteout::Hide);
}

}
