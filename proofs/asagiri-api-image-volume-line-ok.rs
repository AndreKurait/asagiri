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

/// No LF, CR or NUL anywhere.
spec fn clean(s: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < s.len() ==> s[i] != 10u8 && s[i] != 13u8 && s[i] != 0u8
}

spec fn hex(b: u8) -> bool {
    (0x30u8 <= b && b <= 0x39u8) || (0x61u8 <= b && b <= 0x66u8)
}

/// Byte `k` of a digest that begins at `p`: `sha256:`, then lowercase hex.
spec fn digest_byte(s: Seq<u8>, p: int, k: int) -> bool {
    if k - p < 7 {
        s[k] == utf8("sha256:")[k - p]
    } else {
        hex(s[k])
    }
}

/// `s[p..e]` is `sha256:` and 64 lowercase hex digits.
spec fn digest(s: Seq<u8>, p: int, e: int) -> bool {
    e - p == 71 && forall|k: int| p <= k < e ==> #[trigger] digest_byte(s, p, k)
}

/// Every comma-separated item of `s[p..b]` is a digest.
spec fn digests(s: Seq<u8>, p: int, b: int) -> bool
    decreases b - p,
{
    let e = next(s, p, b, 0x2cu8);
    if e < p || e >= b {
        digest(s, p, e)
    } else {
        digest(s, p, e) && digests(s, e + 1, b)
    }
}

/// A `..` component of the path `s[a..b]` begins at `k`.
spec fn dotdot_at(s: Seq<u8>, a: int, b: int, k: int) -> bool {
    a <= k && k + 1 < b && s[k] == 0x2eu8 && s[k + 1] == 0x2eu8
        && (k == a || s[k - 1] == 0x2fu8) && (k + 2 == b || s[k + 2] == 0x2fu8)
}

/// The path `s[a..b]`, split at every `/`, has no `..` component.
spec fn no_dotdot(s: Seq<u8>, a: int, b: int) -> bool {
    forall|k: int| !#[trigger] dotdot_at(s, a, b, k)
}

/// An absolute target with no `..` component.
spec fn target(s: Seq<u8>, a: int, b: int) -> bool {
    a < b && s[a] == 0x2fu8 && no_dotdot(s, a, b)
}

/// `image`, `ro`, or `sub=` and a nonempty relative path with no `..`.
spec fn flag(s: Seq<u8>, p: int, e: int) -> bool {
    s.subrange(p, e) =~= utf8("ro") || s.subrange(p, e) =~= utf8("image") || (
        e - p > 4 && s.subrange(p, p + 4) =~= utf8("sub=") && s[p + 4] != 0x2fu8 && no_dotdot(s, p + 4, e)
    )
}

/// Every comma-separated item of `s[p..b]` is a flag.
spec fn flags(s: Seq<u8>, p: int, b: int) -> bool
    decreases b - p,
{
    let e = next(s, p, b, 0x2cu8);
    if e < p || e >= b {
        flag(s, p, e)
    } else {
        flag(s, p, e) && flags(s, e + 1, b)
    }
}

/// Some comma-separated item of `s[p..b]` is `ro`.
spec fn has_ro(s: Seq<u8>, p: int, b: int) -> bool
    decreases b - p,
{
    let e = next(s, p, b, 0x2cu8);
    if e < p || e >= b {
        s.subrange(p, e) =~= utf8("ro")
    } else {
        s.subrange(p, e) =~= utf8("ro") || has_ro(s, e + 1, b)
    }
}

/// The line: clean, three tab-separated fields (layers, target, flags), each
/// as described above, with `ro` among the flags.
spec fn image_volume_line(s: Seq<u8>) -> bool {
    let n = s.len() as int;
    let t1 = next(s, 0, n, 9u8);
    let t2 = next(s, t1 + 1, n, 9u8);
    clean(s) && t1 < n && t2 < n && next(s, t2 + 1, n, 9u8) == n
        && digests(s, 0, t1) && target(s, t1 + 1, t2) && flags(s, t2 + 1, n) && has_ro(s, t2 + 1, n)
}

/// What the line needs besides its layers.
spec fn after_layers(s: Seq<u8>, t1: int, t2: int) -> bool {
    target(s, t1 + 1, t2) && flags(s, t2 + 1, s.len() as int) && has_ro(s, t2 + 1, s.len() as int)
}

proof fn words()
    ensures
        utf8("sha256:") =~= SHA256@,
        utf8("ro") =~= RO@,
        utf8("image") =~= IMAGE@,
        utf8("sub=") =~= SUB@,
{
    reveal_strlit("sha256:");
    reveal_strlit("ro");
    reveal_strlit("image");
    reveal_strlit("sub=");
    is_ascii_chars_encode_utf8("sha256:"@);
    is_ascii_chars_encode_utf8("ro"@);
    is_ascii_chars_encode_utf8("image"@);
    is_ascii_chars_encode_utf8("sub="@);
}

/// `next` stays within `[p, b]`, stops at a `c`, and skips none.
proof fn next_bounds(s: Seq<u8>, p: int, b: int, c: u8)
    requires
        0 <= p <= b <= s.len(),
    ensures
        p <= next(s, p, b, c) <= b,
        next(s, p, b, c) < b ==> s[next(s, p, b, c)] == c,
        forall|k: int| p <= k < next(s, p, b, c) ==> s[k] != c,
    decreases b - p,
{
    if p < b && s[p] != c {
        next_bounds(s, p + 1, b, c);
    }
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
fn image_volume_line_ok(line: &[u8]) -> (result: bool)
    ensures
        result == image_volume_line(line@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Nothing at all: no fields.
    let empty: [u8; 0] = [];
    let r = image_volume_line_ok(empty.as_slice());
    assert(!r);
    // What the CRI service writes: one layer, a target, `ro`.
    proof {
        words();
    }
    let mut v: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i < 7
        invariant
            0 <= i <= 7,
            v@.len() == i,
            forall|k: int| 0 <= k < i ==> v@[k] == SHA256@[k],
        decreases 7 - i,
    {
        v.push(SHA256[i]);
        i += 1;
    }
    while i < 71
        invariant
            7 <= i <= 71,
            v@.len() == i,
            forall|k: int| 0 <= k < 7 ==> v@[k] == SHA256@[k],
            forall|k: int| 7 <= k < i ==> v@[k] == 0x30u8,
        decreases 71 - i,
    {
        v.push(b'0');
        i += 1;
    }
    v.push(b'\t');
    v.push(b'/');
    v.push(b'a');
    v.push(b'\t');
    v.push(b'r');
    v.push(b'o');
    proof {
        let s = v@;
        assert(s.len() == 77);
        assert(s[71] == 9u8 && s[72] == 0x2fu8 && s[73] == 0x61u8 && s[74] == 9u8 && s[75] == 0x72u8 && s[76] == 0x6fu8);
        assert(clean(s));
        next_is(s, 0, 77, 9u8, 71);
        next_is(s, 72, 77, 9u8, 74);
        next_is(s, 75, 77, 9u8, 77);
        next_is(s, 0, 71, 0x2cu8, 71);
        next_is(s, 75, 77, 0x2cu8, 77);
        assert forall|k: int| 0 <= k < 71 implies #[trigger] digest_byte(s, 0, k) by {
            if k < 7 {
                assert(s[k] == SHA256@[k]);
            } else {
                assert(s[k] == 0x30u8);
            }
        }
        assert(digest(s, 0, 71));
        assert(digests(s, 0, 71));
        assert forall|k: int| !#[trigger] dotdot_at(s, 72, 74, k) by {
            if 72 <= k && k + 1 < 74 {
                assert(k == 72);
            }
        }
        assert(target(s, 72, 74));
        assert(s.subrange(75, 77) =~= utf8("ro"));
        assert(flags(s, 75, 77));
        assert(has_ro(s, 75, 77));
        assert(image_volume_line(s));
    }
    let r = image_volume_line_ok(v.as_slice());
    assert(r);
}

}
