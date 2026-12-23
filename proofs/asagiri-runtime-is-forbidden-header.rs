use vstd::prelude::*;

verus! {

// ASCII lowercase of one byte; every other byte stays as it is.
spec fn lower(b: u8) -> u8 {
    if b'A' <= b <= b'Z' { (b + 32) as u8 } else { b }
}

spec fn lowered(s: Seq<u8>) -> Seq<u8> {
    s.map_values(|b: u8| lower(b))
}

spec fn has_line_break(s: Seq<u8>) -> bool {
    exists|i: int| 0 <= i < s.len() && (s[i] == b'\r' || s[i] == b'\n')
}

// The lowercased names Asagiri never forwards: hop-by-hop and framing headers
// and every header that begins with "proxy-".
spec fn forbidden_name(l: Seq<u8>) -> bool {
    l =~= seq![b'h', b'o', b's', b't']
    || l =~= seq![b'c', b'o', b'n', b'n', b'e', b'c', b't', b'i', b'o', b'n']
    || l =~= seq![b'k', b'e', b'e', b'p', b'-', b'a', b'l', b'i', b'v', b'e']
    || l =~= seq![b't', b'r', b'a', b'n', b's', b'f', b'e', b'r', b'-', b'e', b'n', b'c', b'o', b'd', b'i', b'n', b'g']
    || l =~= seq![b'c', b'o', b'n', b't', b'e', b'n', b't', b'-', b'l', b'e', b'n', b'g', b't', b'h']
    || l =~= seq![b'u', b'p', b'g', b'r', b'a', b'd', b'e']
    || l =~= seq![b't', b'e']
    || l =~= seq![b't', b'r', b'a', b'i', b'l', b'e', b'r']
    || (l.len() >= 6 && l.subrange(0, 6) =~= seq![b'p', b'r', b'o', b'x', b'y', b'-'])
}

fn forbidden_header_bytes(name: &[u8]) -> (result: bool)
    ensures
        result == (has_line_break(name@) || forbidden_name(lowered(name@))),
        has_line_break(name@) ==> result,
        name@.len() == 0 ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = forbidden_header_bytes(&[b'H', b'o', b's', b't']);
    assert(lowered(seq![b'H', b'o', b's', b't']) =~= seq![b'h', b'o', b's', b't']);
    assert(r);
    let r = forbidden_header_bytes(&[b'T', b'E']);
    assert(lowered(seq![b'T', b'E']) =~= seq![b't', b'e']);
    assert(r);
    let r = forbidden_header_bytes(&[b'K', b'e', b'e', b'p', b'-', b'A', b'l', b'i', b'v', b'e']);
    assert(lowered(seq![b'K', b'e', b'e', b'p', b'-', b'A', b'l', b'i', b'v', b'e'])
        =~= seq![b'k', b'e', b'e', b'p', b'-', b'a', b'l', b'i', b'v', b'e']);
    assert(r);
    let r = forbidden_header_bytes(&[b'P', b'R', b'O', b'X', b'Y', b'-']);
    assert(lowered(seq![b'P', b'R', b'O', b'X', b'Y', b'-']).subrange(0, 6) =~= seq![b'p', b'r', b'o', b'x', b'y', b'-']);
    assert(r);
    let r = forbidden_header_bytes(&[b'P', b'r', b'o', b'x', b'y', b'-', b'A', b'u', b't', b'h']);
    assert(lowered(seq![b'P', b'r', b'o', b'x', b'y', b'-', b'A', b'u', b't', b'h']).subrange(0, 6)
        =~= seq![b'p', b'r', b'o', b'x', b'y', b'-']);
    assert(r);
    let r = forbidden_header_bytes(&[b'X', b'\r', b'\n', b'Y']);
    assert(seq![b'X', b'\r', b'\n', b'Y'][1] == b'\r');
    assert(r);
    let r = forbidden_header_bytes(&[b'\n']);
    assert(seq![b'\n'][0] == b'\n');
    assert(r);
    // Not forbidden: the empty name, "Accept", "Hosts", "proxy" (no dash), "T"
    let r = forbidden_header_bytes(&[]);
    assert(!r);
    let r = forbidden_header_bytes(&[b'A', b'c', b'c', b'e', b'p', b't']);
    assert(lowered(seq![b'A', b'c', b'c', b'e', b'p', b't']) =~= seq![b'a', b'c', b'c', b'e', b'p', b't']);
    assert(!has_line_break(seq![b'A', b'c', b'c', b'e', b'p', b't']));
    assert(!r);
    let r = forbidden_header_bytes(&[b'H', b'o', b's', b't', b's']);
    assert(lowered(seq![b'H', b'o', b's', b't', b's']) =~= seq![b'h', b'o', b's', b't', b's']);
    assert(!has_line_break(seq![b'H', b'o', b's', b't', b's']));
    assert(!r);
    let r = forbidden_header_bytes(&[b'p', b'r', b'o', b'x', b'y']);
    assert(lowered(seq![b'p', b'r', b'o', b'x', b'y']) =~= seq![b'p', b'r', b'o', b'x', b'y']);
    assert(!has_line_break(seq![b'p', b'r', b'o', b'x', b'y']));
    assert(!r);
    let r = forbidden_header_bytes(&[b'T']);
    assert(lowered(seq![b'T']) =~= seq![b't']);
    assert(!has_line_break(seq![b'T']));
    assert(!r);
}

}
