use vstd::prelude::*;

verus! {

/// A Windows path separator: `\` or `/`.
spec fn sep(b: u8) -> bool {
    b == 0x5cu8 || b == 0x2fu8
}

/// ASCII lowercase of one byte, as `u8::to_ascii_lowercase`.
spec fn lower(b: u8) -> u8 {
    if 0x41u8 <= b && b <= 0x5au8 { (b + 32) as u8 } else { b }
}

/// A segment, ASCII-lowercased.
spec fn lowered(seg: Seq<u8>) -> Seq<u8> {
    Seq::new(seg.len(), |k: int| lower(seg[k]))
}

/// How many separators `s` starts with from `i`.
spec fn lead_len(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if 0 <= i < s.len() && sep(s[i]) { 1 + lead_len(s, i + 1) } else { 0 }
}

/// Where the segment starting at `i` ends: the next separator or the end.
spec fn seg_end(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if i < 0 || i >= s.len() || sep(s[i]) { i } else { seg_end(s, i + 1) }
}

proof fn lemma_seg_end_bounds(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
    ensures
        i <= seg_end(s, i) <= s.len(),
    decreases s.len() - i,
{
    if i < s.len() && !sep(s[i]) {
        lemma_seg_end_bounds(s, i + 1);
    }
}

/// A segment that names something: not empty and not `.`.
spec fn kept(seg: Seq<u8>) -> bool {
    seg.len() > 1 || (seg.len() == 1 && seg[0] != 0x2eu8)
}

/// The kept segments of `s` from `i` on, lowercased and joined by `/`;
/// `joined` means a segment was written before, so the next needs a `/`.
spec fn segments(s: Seq<u8>, i: int, joined: bool) -> Seq<u8>
    decreases s.len() - i via segments_decreases
{
    if i < 0 || i >= s.len() {
        Seq::empty()
    } else {
        let j = seg_end(s, i);
        let next = if j < s.len() { j + 1 } else { j };
        if kept(s.subrange(i, j)) {
            (if joined { seq![0x2fu8] } else { Seq::empty() }) + lowered(s.subrange(i, j)) + segments(s, next, true)
        } else {
            segments(s, next, joined)
        }
    }
}

#[via_fn]
proof fn segments_decreases(s: Seq<u8>, i: int, joined: bool) {
    if 0 <= i < s.len() {
        lemma_seg_end_bounds(s, i);
    }
}

/// The key: the leading separators as `/`, then the joined segments; empty
/// when no segment is left; a lone drive `x:` gets its root `/`.
spec fn key(s: Seq<u8>) -> Seq<u8> {
    let l = lead_len(s, 0);
    let body = segments(s, l, false);
    let k = Seq::new(l as nat, |_k: int| 0x2fu8) + body;
    if body.len() == 0 {
        Seq::empty()
    } else if k.len() == 2 && k[1] == 0x3au8 {
        k.push(0x2fu8)
    } else {
        k
    }
}

proof fn lemma_lead(s: Seq<u8>, i: int, n: int)
    requires
        0 <= i <= n <= s.len(),
        forall|k: int| i <= k < n ==> sep(#[trigger] s[k]),
        n == s.len() || !sep(s[n]),
    ensures
        lead_len(s, i) == n - i,
    decreases n - i,
{
    if i < n {
        lemma_lead(s, i + 1, n);
    }
}

proof fn lemma_seg(s: Seq<u8>, i: int, n: int)
    requires
        0 <= i <= n <= s.len(),
        forall|k: int| i <= k < n ==> !sep(#[trigger] s[k]),
        n == s.len() || sep(s[n]),
    ensures
        seg_end(s, i) == n,
    decreases n - i,
{
    if i < n {
        lemma_seg(s, i + 1, n);
    }
}

/* EXECUTABLE_ITEMS */

fn path_key(s: &[u8]) -> (result: Vec<u8>)
    ensures
        result@ == key(s@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // A `.` segment and a trailing separator drop: C:\A\.\b\ is c:/a/b.
    let w1: [u8; 9] = [b'C', b':', b'\\', b'A', b'\\', b'.', b'\\', b'b', b'\\'];
    let r = path_key(&w1);
    assert(w1@ == seq![0x43u8, 0x3au8, 0x5cu8, 0x41u8, 0x5cu8, 0x2eu8, 0x5cu8, 0x62u8, 0x5cu8]);
    assert(key(seq![0x43u8, 0x3au8, 0x5cu8, 0x41u8, 0x5cu8, 0x2eu8, 0x5cu8, 0x62u8, 0x5cu8]) == seq![0x63u8, 0x3au8, 0x2fu8, 0x61u8, 0x2fu8, 0x62u8]) by (compute);
    assert(r@ == seq![0x63u8, 0x3au8, 0x2fu8, 0x61u8, 0x2fu8, 0x62u8]);
    // Doubled and mixed separators are one: c:/a//b is c:/a/b.
    let w3: [u8; 7] = [b'c', b':', b'/', b'a', b'/', b'/', b'b'];
    let r = path_key(&w3);
    assert(w3@ == seq![0x63u8, 0x3au8, 0x2fu8, 0x61u8, 0x2fu8, 0x2fu8, 0x62u8]);
    assert(key(seq![0x63u8, 0x3au8, 0x2fu8, 0x61u8, 0x2fu8, 0x2fu8, 0x62u8]) == seq![0x63u8, 0x3au8, 0x2fu8, 0x61u8, 0x2fu8, 0x62u8]) by (compute);
    assert(r@ == seq![0x63u8, 0x3au8, 0x2fu8, 0x61u8, 0x2fu8, 0x62u8]);
    // A drive alone keeps its root.
    let w5: [u8; 2] = [b'C', b':'];
    let r = path_key(&w5);
    assert(w5@ == seq![0x43u8, 0x3au8]);
    assert(key(seq![0x43u8, 0x3au8]) == seq![0x63u8, 0x3au8, 0x2fu8]) by (compute);
    assert(r@ == seq![0x63u8, 0x3au8, 0x2fu8]);
    let w6: [u8; 3] = [b'C', b':', b'\\'];
    let r = path_key(&w6);
    assert(w6@ == seq![0x43u8, 0x3au8, 0x5cu8]);
    assert(key(seq![0x43u8, 0x3au8, 0x5cu8]) == seq![0x63u8, 0x3au8, 0x2fu8]) by (compute);
    assert(r@ == seq![0x63u8, 0x3au8, 0x2fu8]);
    let w7: [u8; 4] = [b'D', b':', b'\\', b'\\'];
    let r = path_key(&w7);
    assert(w7@ == seq![0x44u8, 0x3au8, 0x5cu8, 0x5cu8]);
    assert(key(seq![0x44u8, 0x3au8, 0x5cu8, 0x5cu8]) == seq![0x64u8, 0x3au8, 0x2fu8]) by (compute);
    assert(r@ == seq![0x64u8, 0x3au8, 0x2fu8]);
    // UNC and rooted paths keep their leading separators.
    let w9: [u8; 12] = [b'\\', b'\\', b'S', b'r', b'v', b'\\', b'S', b'h', b'a', b'r', b'e', b'\\'];
    let r = path_key(&w9);
    assert(w9@ == seq![0x5cu8, 0x5cu8, 0x53u8, 0x72u8, 0x76u8, 0x5cu8, 0x53u8, 0x68u8, 0x61u8, 0x72u8, 0x65u8, 0x5cu8]);
    assert(key(seq![0x5cu8, 0x5cu8, 0x53u8, 0x72u8, 0x76u8, 0x5cu8, 0x53u8, 0x68u8, 0x61u8, 0x72u8, 0x65u8, 0x5cu8]) == seq![0x2fu8, 0x2fu8, 0x73u8, 0x72u8, 0x76u8, 0x2fu8, 0x73u8, 0x68u8, 0x61u8, 0x72u8, 0x65u8]) by (compute);
    assert(r@ == seq![0x2fu8, 0x2fu8, 0x73u8, 0x72u8, 0x76u8, 0x2fu8, 0x73u8, 0x68u8, 0x61u8, 0x72u8, 0x65u8]);
    let w10: [u8; 2] = [b'\\', b'x'];
    let r = path_key(&w10);
    assert(w10@ == seq![0x5cu8, 0x78u8]);
    assert(key(seq![0x5cu8, 0x78u8]) == seq![0x2fu8, 0x78u8]) by (compute);
    assert(r@ == seq![0x2fu8, 0x78u8]);
    // `..` is a name here, never resolved.
    let w12: [u8; 6] = [b'a', b'\\', b'.', b'.', b'\\', b'b'];
    let r = path_key(&w12);
    assert(w12@ == seq![0x61u8, 0x5cu8, 0x2eu8, 0x2eu8, 0x5cu8, 0x62u8]);
    assert(key(seq![0x61u8, 0x5cu8, 0x2eu8, 0x2eu8, 0x5cu8, 0x62u8]) == seq![0x61u8, 0x2fu8, 0x2eu8, 0x2eu8, 0x2fu8, 0x62u8]) by (compute);
    assert(r@ == seq![0x61u8, 0x2fu8, 0x2eu8, 0x2eu8, 0x2fu8, 0x62u8]);
    // No segment left: the empty key.
    let w14: [u8; 0] = [];
    let r = path_key(&w14);
    assert(w14@ == Seq::<u8>::empty());
    assert(key(Seq::<u8>::empty()) == Seq::<u8>::empty()) by (compute);
    assert(r@ == Seq::<u8>::empty());
    let w15: [u8; 1] = [b'/'];
    let r = path_key(&w15);
    assert(w15@ == seq![0x2fu8]);
    assert(key(seq![0x2fu8]) == Seq::<u8>::empty()) by (compute);
    assert(r@ == Seq::<u8>::empty());
    let w16: [u8; 2] = [b'.', b'\\'];
    let r = path_key(&w16);
    assert(w16@ == seq![0x2eu8, 0x5cu8]);
    assert(key(seq![0x2eu8, 0x5cu8]) == Seq::<u8>::empty()) by (compute);
    assert(r@ == Seq::<u8>::empty());
    // Only ASCII letters fold; other bytes stay.
    let w18: [u8; 11] = [b'D', b':', b'\\', b'A', b's', b'a', b'g', b'i', b'r', b'i', b'2'];
    let r = path_key(&w18);
    assert(w18@ == seq![0x44u8, 0x3au8, 0x5cu8, 0x41u8, 0x73u8, 0x61u8, 0x67u8, 0x69u8, 0x72u8, 0x69u8, 0x32u8]);
    assert(key(seq![0x44u8, 0x3au8, 0x5cu8, 0x41u8, 0x73u8, 0x61u8, 0x67u8, 0x69u8, 0x72u8, 0x69u8, 0x32u8]) == seq![0x64u8, 0x3au8, 0x2fu8, 0x61u8, 0x73u8, 0x61u8, 0x67u8, 0x69u8, 0x72u8, 0x69u8, 0x32u8]) by (compute);
    assert(r@ == seq![0x64u8, 0x3au8, 0x2fu8, 0x61u8, 0x73u8, 0x61u8, 0x67u8, 0x69u8, 0x72u8, 0x69u8, 0x32u8]);
}

}
