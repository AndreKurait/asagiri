use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// ASCII lowercase of one byte; every other byte is itself.
spec fn lower(c: u8) -> u8 {
    if b'A' <= c <= b'Z' { (c + 32) as u8 } else { c }
}

// `.asagiri.local` and `.asagiri.localhost`, the names the authority's
// constraints allow, with the dot before them.
spec fn local_suffix() -> Seq<u8> {
    seq![b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l']
}

spec fn localhost_suffix() -> Seq<u8> {
    seq![b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't']
}

// The length of the name once one trailing dot is dropped.
spec fn name_len(h: Seq<u8>) -> int {
    if h.len() > 0 && h[h.len() - 1] == b'.' { h.len() - 1 } else { h.len() as int }
}

// The first n bytes of h end in s, letter case aside.
spec fn ends_ci(h: Seq<u8>, n: int, s: Seq<u8>) -> bool {
    s.len() <= n && forall|k: int| 0 <= k < s.len() ==> lower(h[n - s.len() + k]) == #[trigger] s[k]
}

// A byte a label may hold: an ASCII letter, a digit or `-`.
spec fn label_char(c: u8) -> bool {
    (b'a' <= c <= b'z') || (b'A' <= c <= b'Z') || (b'0' <= c <= b'9') || c == b'-'
}

// How many bytes of the label that is open at position j precede it.
spec fn run(h: Seq<u8>, j: int) -> nat
    decreases j,
{
    if j <= 0 { 0 } else if h[j - 1] == b'.' { 0 } else { run(h, j - 1) + 1 }
}

// Byte j of a name keeps it valid: a dot closes a nonempty label that does
// not end with `-`; any other byte is a letter, a digit or `-`, is not a `-`
// starting a label, and has at most 62 bytes of its label before it.
spec fn byte_ok(h: Seq<u8>, j: int) -> bool {
    if h[j] == b'.' {
        j > 0 && h[j - 1] != b'.' && h[j - 1] != b'-'
    } else {
        label_char(h[j]) && (h[j] == b'-' ==> j > 0 && h[j - 1] != b'.') && run(h, j) < 63
    }
}

// The first n bytes of h are dot-separated labels, each 1..=63 bytes of
// letters, digits and `-`, none starting or ending with `-`.
spec fn labels_ok(h: Seq<u8>, n: int) -> bool {
    &&& n > 0
    &&& forall|j: int| 0 <= j < n ==> #[trigger] byte_ok(h, j)
    // The last label is nonempty and does not end with `-`.
    &&& h[n - 1] != b'.' && h[n - 1] != b'-'
}

spec fn ours(h: Seq<u8>) -> bool {
    let n = name_len(h);
    &&& 1 <= n <= 253
    &&& ends_ci(h, n, local_suffix()) || ends_ci(h, n, localhost_suffix())
    &&& labels_ok(h, n)
}

fn ours_bytes(host: &[u8]) -> (result: bool)
    ensures
        result == ours(host@),
        result ==> 1 <= name_len(host@) <= 253,
        result ==> (ends_ci(host@, name_len(host@), local_suffix()) || ends_ci(host@, name_len(host@), localhost_suffix())),
        result ==> labels_ok(host@, name_len(host@)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // a.asagiri.local
    let good: [u8; 16] = [b'a', b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l', b'.'];
    proof {
        reveal_with_fuel(run, 17);
        assert(name_len(good@) == 15);
        assert(ends_ci(good@, 15, local_suffix()));
    }
    let ok = ours_bytes(&good);
    assert(ok);
    // asagiri.local: the bare suffix.
    let bare: [u8; 13] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l'];
    let refused = ours_bytes(&bare);
    assert(!refused);
    // -.asagiri.local: a label starting with `-`.
    let dash: [u8; 15] = [b'-', b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l'];
    assert(!byte_ok(dash@, 0));
    assert(!labels_ok(dash@, 15));
    let refused = ours_bytes(&dash);
    assert(!refused);
    // *.asagiri.local
    let star: [u8; 15] = [b'*', b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l'];
    assert(!byte_ok(star@, 0));
    assert(!labels_ok(star@, 15));
    let refused = ours_bytes(&star);
    assert(!refused);
    let empty: [u8; 0] = [];
    let refused = ours_bytes(&empty);
    assert(!refused);
}

}
