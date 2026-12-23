// The runner inserts the production body of crates/asagiri/src/share/crlf_line_spans.rs,
// adding only the loop invariant from asagiri-share-crlf-line-spans-loop.txt.
use vstd::prelude::*;

verus! {

/// A head made of nonempty lines joined by CR LF, with no other CR or LF: not
/// empty, every CR followed by LF, every LF preceded by CR, no CR first, no LF
/// last, and no LF followed by CR (an empty line).
spec fn well_formed(s: Seq<u8>) -> bool {
    &&& s.len() > 0
    &&& s[0] != 13
    &&& s[s.len() - 1] != 10
    &&& forall|i: int| 0 <= i < s.len() && #[trigger] s[i] == 13 ==> i + 1 < s.len() && s[i + 1] == 10
    &&& forall|i: int| 0 <= i < s.len() && #[trigger] s[i] == 10 ==> i >= 1 && s[i - 1] == 13
    &&& forall|i: int| 0 <= i < s.len() && #[trigger] s[i] == 10 && i + 1 < s.len() ==> s[i + 1] != 13
}

/// The spans are the lines of s: in order, nonempty, free of CR and LF,
/// separated by exactly CR LF, from the first byte to the last.
spec fn lines_of(s: Seq<u8>, v: Seq<(usize, usize)>) -> bool {
    &&& v.len() >= 1
    &&& v[0].0 == 0
    &&& v[v.len() - 1].1 == s.len()
    &&& forall|k: int| 0 <= k < v.len() ==> (#[trigger] v[k]).0 < v[k].1 <= s.len()
    &&& forall|k: int| 0 <= k < v.len() - 1 ==> (#[trigger] v[k]).1 + 2 == v[k + 1].0
    &&& forall|k: int| 0 <= k < v.len() - 1 ==> s[(#[trigger] v[k]).1 as int] == 13 && s[v[k].1 + 1] == 10
    &&& forall|k: int, j: int| 0 <= k < v.len() && (#[trigger] v[k]).0 <= j < v[k].1 ==> #[trigger] s[j] != 13 && s[j] != 10
}

fn crlf_line_spans(head: &[u8]) -> (result: Option<Vec<(usize, usize)>>)
    ensures
        result matches Some(v) ==> lines_of(head@, v@),
        result is None ==> !well_formed(head@),
        result is Some ==> well_formed(head@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "a\r\nbc": two lines.
    let two: [u8; 5] = [97, 13, 10, 98, 99];
    let r = crlf_line_spans(&two);
    assert(two@[0] == 97 && two@[1] == 13 && two@[2] == 10 && two@[3] == 98 && two@[4] == 99);
    assert(well_formed(two@));
    assert(r is Some);
    // "a": one line.
    let one: [u8; 1] = [97];
    let r = crlf_line_spans(&one);
    assert(one@[0] == 97);
    assert(well_formed(one@));
    assert(r is Some);
    // The empty head.
    let empty: [u8; 0] = [];
    let r = crlf_line_spans(&empty);
    assert(r is None);
    // "a\nb": a bare LF.
    let lf: [u8; 3] = [97, 10, 98];
    let r = crlf_line_spans(&lf);
    assert(lf@[1] == 10 && lf@[0] == 97);
    assert(r is None);
    // "a\rb": a bare CR.
    let cr: [u8; 3] = [97, 13, 98];
    let r = crlf_line_spans(&cr);
    assert(cr@[1] == 13 && cr@[2] == 98);
    assert(r is None);
    // "a\r\n": an empty last line.
    let trailing: [u8; 3] = [97, 13, 10];
    let r = crlf_line_spans(&trailing);
    assert(trailing@[2] == 10);
    assert(r is None);
    // "a\r\n\r\nb": an empty line in the middle.
    let blank: [u8; 6] = [97, 13, 10, 13, 10, 98];
    let r = crlf_line_spans(&blank);
    assert(blank@[2] == 10 && blank@[3] == 13);
    assert(r is None);
    // "\r\na": an empty first line.
    let first: [u8; 3] = [13, 10, 97];
    let r = crlf_line_spans(&first);
    assert(first@[0] == 13);
    assert(r is None);
}

}
