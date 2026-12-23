use vstd::prelude::*;

verus! {

/// A byte the stem keeps as it is.
pub open spec fn allowed(b: u8) -> bool {
    (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || (b'0' <= b <= b'9') || b == b'-' || b == b'_' || b == b'.'
}

/// A UTF-8 continuation byte: the second to fourth byte of a character.
pub open spec fn continuation(b: u8) -> bool {
    0x80 <= b <= 0xBF
}

/// The label with every character outside `allowed` replaced by one `-`.
pub open spec fn mapped(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() == 0 {
        Seq::<u8>::empty()
    } else {
        let before = mapped(s.drop_last());
        let b = s.last();
        if allowed(b) {
            before.push(b)
        } else if continuation(b) {
            before
        } else {
            before.push(b'-')
        }
    }
}

/// The number of characters of a UTF-8 text: its bytes that start one.
pub open spec fn chars(s: Seq<u8>) -> nat
    decreases s.len(),
{
    if s.len() == 0 {
        0
    } else {
        chars(s.drop_last()) + if continuation(s.last()) { 0nat } else { 1nat }
    }
}

/// Nothing is left once `-` and `.` are trimmed from both ends.
pub open spec fn only_trim(s: Seq<u8>) -> bool {
    forall|j: int| 0 <= j < s.len() ==> (s[j] == b'-' || s[j] == b'.')
}

/// A byte that survives trimming: kept, and neither `-` nor `.`.
pub open spec fn names(b: u8) -> bool {
    allowed(b) && b != b'-' && b != b'.'
}

/// Some byte of the label survives trimming.
pub open spec fn keeps_name(s: Seq<u8>) -> bool
    decreases s.len(),
{
    s.len() > 0 && (keeps_name(s.drop_last()) || names(s.last()))
}

proof fn trim_iff_no_name(s: Seq<u8>)
    ensures
        only_trim(mapped(s)) == !keeps_name(s),
    decreases s.len(),
{
    if s.len() > 0 {
        trim_iff_no_name(s.drop_last());
        let p = mapped(s.drop_last());
        let b = s.last();
        if allowed(b) || !continuation(b) {
            let q = mapped(s);
            assert(q.len() == p.len() + 1);
            assert(forall|j: int| 0 <= j < p.len() ==> q[j] == p[j]);
            assert(q[p.len() as int] == if allowed(b) { b } else { b'-' });
        }
    }
}

pub open spec fn image() -> Seq<u8> {
    seq![b'i', b'm', b'a', b'g', b'e']
}

/* EXECUTABLE_ITEMS */

fn sbom_stem(file: &[u8]) -> (result: Vec<u8>)
    ensures
        // The stem is the mapped label, or `image` when only `-` and `.` are left.
        result@ == if only_trim(mapped(file@)) { image() } else { mapped(file@) },
        // One output byte per input character, unless replaced by `image`.
        !only_trim(mapped(file@)) ==> result@.len() == chars(file@),
        // Every byte is in A-Z a-z 0-9 - _ . (no '/', '\\', NUL, space or ':').
        forall|j: int| 0 <= j < result@.len() ==> allowed(#[trigger] result@[j]),
        // Never empty, `.` or `..`.
        result@.len() > 0,
        result@ != seq![b'.'],
        result@ != seq![b'.', b'.'],
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = sbom_stem(&empty);
    assert(r@ == image());
    let dots: [u8; 2] = [b'.', b'.'];
    let r = sbom_stem(&dots);
    assert(r@ == image()) by {
        assert(dots@.drop_last() =~= seq![b'.']);
        assert(dots@.drop_last().drop_last() =~= Seq::<u8>::empty());
        reveal_with_fuel(keeps_name, 3);
        trim_iff_no_name(dots@);
    }
    let slash: [u8; 1] = [b'/'];
    let r = sbom_stem(&slash);
    assert(r@ == image()) by {
        assert(slash@.drop_last() =~= Seq::<u8>::empty());
        reveal_with_fuel(keeps_name, 2);
        trim_iff_no_name(slash@);
    }
    // "a/b: _"
    let path: [u8; 6] = [b'a', b'/', b'b', b':', b' ', b'_'];
    let r = sbom_stem(&path);
    assert(r@ =~= seq![b'a', b'-', b'b', b'-', b'-', b'_']) by {
        assert(path@.drop_last() =~= seq![b'a', b'/', b'b', b':', b' ']);
        assert(path@.drop_last().drop_last() =~= seq![b'a', b'/', b'b', b':']);
        assert(path@.drop_last().drop_last().drop_last() =~= seq![b'a', b'/', b'b']);
        assert(path@.drop_last().drop_last().drop_last().drop_last() =~= seq![b'a', b'/']);
        assert(path@.drop_last().drop_last().drop_last().drop_last().drop_last() =~= seq![b'a']);
        assert(path@.drop_last().drop_last().drop_last().drop_last().drop_last().drop_last() =~= Seq::<u8>::empty());
        reveal_with_fuel(mapped, 7);
        reveal_with_fuel(keeps_name, 7);
        trim_iff_no_name(path@);
    }
    // "\u{e9}1": a two-byte character becomes one `-`.
    let accent: [u8; 3] = [0xC3u8, 0xA9u8, b'1'];
    let r = sbom_stem(&accent);
    assert(r@ =~= seq![b'-', b'1']) by {
        assert(accent@.drop_last() =~= seq![0xC3u8, 0xA9u8]);
        assert(accent@.drop_last().drop_last() =~= seq![0xC3u8]);
        assert(accent@.drop_last().drop_last().drop_last() =~= Seq::<u8>::empty());
        reveal_with_fuel(mapped, 4);
        reveal_with_fuel(keeps_name, 4);
        trim_iff_no_name(accent@);
    }
}

}
