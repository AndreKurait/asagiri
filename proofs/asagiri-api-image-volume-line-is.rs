use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The UTF-8 bytes of a text (what `str::as_bytes` returns).
spec fn utf8(text: &str) -> Seq<u8> {
    encode_utf8(text@)
}

/// The first `c` in `s[p..b]`, or `b` when there is none: where the item
/// that `str::split` gives from `p` ends.
spec fn next(s: Seq<u8>, p: int, b: int, c: u8) -> int
    decreases b - p,
{
    if p >= b {
        b
    } else if s[p] == c {
        p
    } else {
        next(s, p + 1, b, c)
    }
}

/// Some comma-separated item of `s[p..b]` is `image`.
spec fn has_image(s: Seq<u8>, p: int, b: int) -> bool
    decreases b - p,
{
    let e = next(s, p, b, 0x2cu8);
    if e < p || e >= b {
        s.subrange(p, e) =~= utf8("image")
    } else {
        s.subrange(p, e) =~= utf8("image") || has_image(s, e + 1, b)
    }
}

/// Exactly three tab-separated fields, `image` among the items of the last.
spec fn image_volume_line(s: Seq<u8>) -> bool {
    let n = s.len() as int;
    let t1 = next(s, 0, n, 9u8);
    let t2 = next(s, t1 + 1, n, 9u8);
    t1 < n && t2 < n && next(s, t2 + 1, n, 9u8) == n && has_image(s, t2 + 1, n)
}

proof fn words()
    ensures
        utf8("image") =~= IMAGE@,
{
    reveal_strlit("image");
    is_ascii_chars_encode_utf8("image"@);
}

/// `next` is `e` when `e` is the first `c` (or the end) from `p`.
proof fn next_is(s: Seq<u8>, p: int, b: int, c: u8, e: int)
    requires
        0 <= p <= e <= b <= s.len(),
        e < b ==> s[e] == c,
        forall|k: int| p <= k < e ==> s[k] != c,
    ensures
        next(s, p, b, c) == e,
    decreases e - p,
{
    if p < e {
        next_is(s, p + 1, b, c, e);
    }
}

#[verifier::loop_isolation(false)]
fn image_volume_line_is(line: &[u8]) -> (result: bool)
    ensures
        result == image_volume_line(line@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        words();
    }
    // Three fields, `image` second of the flags.
    let a: [u8; 12] = [b'x', b'\t', b'/', b'\t', b'r', b'o', b',', b'i', b'm', b'a', b'g', b'e'];
    proof {
        let s = a@;
        next_is(s, 0, 12, 9u8, 1);
        next_is(s, 2, 12, 9u8, 3);
        next_is(s, 4, 12, 9u8, 12);
        next_is(s, 4, 12, 0x2cu8, 6);
        next_is(s, 7, 12, 0x2cu8, 12);
        assert(s.subrange(7, 12) =~= utf8("image"));
        assert(has_image(s, 7, 12));
        assert(has_image(s, 4, 12));
    }
    let r = image_volume_line_is(a.as_slice());
    assert(r);
    // A fourth field makes it another kind of line.
    let b: [u8; 9] = [b'x', b'\t', b'/', b'\t', b'i', b'm', b'a', b'g', b'e'];
    let c: [u8; 10] = [b'x', b'\t', b'/', b'\t', b'i', b'm', b'a', b'g', b'e', b'\t'];
    proof {
        let s = b@;
        next_is(s, 0, 9, 9u8, 1);
        next_is(s, 2, 9, 9u8, 3);
        next_is(s, 4, 9, 9u8, 9);
        next_is(s, 4, 9, 0x2cu8, 9);
        assert(s.subrange(4, 9) =~= utf8("image"));
        let t = c@;
        next_is(t, 0, 10, 9u8, 1);
        next_is(t, 2, 10, 9u8, 3);
        next_is(t, 4, 10, 9u8, 9);
    }
    let r = image_volume_line_is(b.as_slice());
    assert(r);
    let r = image_volume_line_is(c.as_slice());
    assert(!r);
}

}
