use vstd::prelude::*;

verus! {

/// Byte `k` of `s`, zero past its end.
spec fn at(s: Seq<u8>, k: int) -> int {
    if 0 <= k < s.len() { s[k] as int } else { 0 }
}

/// Group `g` of `s` (bytes 3g, 3g+1, 3g+2) as one 24-bit number, high byte first.
spec fn group(s: Seq<u8>, g: int) -> int {
    at(s, 3 * g) * 65536 + at(s, 3 * g + 1) * 256 + at(s, 3 * g + 2)
}

/// The 6-bit part `j` (0 the highest) of a 24-bit number.
spec fn part(x: int, j: int) -> int {
    if j == 0 {
        (x / 262144) % 64
    } else if j == 1 {
        (x / 4096) % 64
    } else if j == 2 {
        (x / 64) % 64
    } else {
        x % 64
    }
}

/// The RFC 4648 base64 alphabet.
spec fn digit(v: int) -> char {
    if v < 26 {
        (65 + v) as char
    } else if v < 52 {
        (97 + v - 26) as char
    } else if v < 62 {
        (48 + v - 52) as char
    } else if v == 62 {
        '+'
    } else {
        '/'
    }
}

/// Character `k` of the encoding of `s`: digit `k % 4` of group `k / 4`, or
/// `=` once that digit lies past the group's bytes.
spec fn sym(s: Seq<u8>, k: int) -> char {
    let g = k / 4;
    let j = k % 4;
    if j <= s.len() - 3 * g { digit(part(group(s, g), j)) } else { '=' }
}

proof fn lemma_bytes(n: u32, b0: u32, b1: u32, b2: u32)
    requires
        b0 < 256,
        b1 < 256,
        b2 < 256,
        n == (b0 << 16) | (b1 << 8) | b2,
    ensures
        n / 65536 == b0,
        (n / 256) % 256 == b1,
        n % 256 == b2,
{
    assert(n / 65536 == b0 && (n / 256) % 256 == b1 && n % 256 == b2) by (bit_vector)
        requires
            b0 < 256,
            b1 < 256,
            b2 < 256,
            n == (b0 << 16) | (b1 << 8) | b2;
}

proof fn lemma_parts(n: u32)
    requires
        n < 0x1000000,
    ensures
        (n >> 18) & 63 == (n / 262144) % 64,
        (n >> 12) & 63 == (n / 4096) % 64,
        (n >> 6) & 63 == (n / 64) % 64,
        n & 63 == n % 64,
        (n >> 18) & 63 < 64,
        (n >> 12) & 63 < 64,
        (n >> 6) & 63 < 64,
        n & 63 < 64,
{
    assert((n >> 18) & 63 == (n / 262144) % 64 && (n >> 12) & 63 == (n / 4096) % 64
        && (n >> 6) & 63 == (n / 64) % 64 && n & 63 == n % 64
        && (n >> 18) & 63 < 64 && (n >> 12) & 63 < 64 && (n >> 6) & 63 < 64 && n & 63 < 64) by (bit_vector);
}

/// The group starting at byte `i` is the number the loop builds from it.
proof fn lemma_group(s: Seq<u8>, i: int, c: int, b0: u32, b1: u32, b2: u32, n: u32)
    requires
        0 <= i < s.len(),
        i % 3 == 0,
        c == if s.len() - i < 3 { s.len() - i } else { 3 },
        b0 == s[i],
        b1 == if c > 1 { s[i + 1] as u32 } else { 0u32 },
        b2 == if c > 2 { s[i + 2] as u32 } else { 0u32 },
        n == (b0 << 16) | (b1 << 8) | b2,
    ensures
        n as int == group(s, i / 3),
        n < 0x1000000,
{
    lemma_bytes(n, b0, b1, b2);
    let g = i / 3;
    assert(i == 3 * g);
    assert(b0 as int == at(s, 3 * g));
    assert(b1 as int == at(s, 3 * g + 1));
    assert(b2 as int == at(s, 3 * g + 2));
}

#[verifier::spinoff_prover]
fn base64(bytes: &[u8]) -> (out: String)
    ensures
        out@.len() == 4 * ((bytes@.len() + 2) / 3),
        forall|k: int| 0 <= k < out@.len() ==> #[trigger] out@[k] == sym(bytes@, k),
        forall|k: int| 0 <= k < out@.len() ==> (#[trigger] out@[k] as int) < 128,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = base64(&empty);
    assert(r@.len() == 0);
    // "f" is "Zg==".
    let f: [u8; 1] = [102];
    let r = base64(&f);
    proof {
        assert(group(f@, 0) == 102 * 65536);
        assert(sym(f@, 0) == 'Z');
        assert(sym(f@, 1) == 'g');
        assert(sym(f@, 2) == '=');
        assert(sym(f@, 3) == '=');
    }
    assert(r@ =~= seq!['Z', 'g', '=', '=']);
    // "fo" is "Zm8=".
    let fo: [u8; 2] = [102, 111];
    let r = base64(&fo);
    proof {
        assert(group(fo@, 0) == 102 * 65536 + 111 * 256);
        assert(sym(fo@, 0) == 'Z');
        assert(sym(fo@, 1) == 'm');
        assert(sym(fo@, 2) == '8');
        assert(sym(fo@, 3) == '=');
    }
    assert(r@ =~= seq!['Z', 'm', '8', '=']);
    // "foo" is "Zm9v".
    let foo: [u8; 3] = [102, 111, 111];
    let r = base64(&foo);
    proof {
        assert(group(foo@, 0) == 102 * 65536 + 111 * 256 + 111);
        assert(sym(foo@, 0) == 'Z');
        assert(sym(foo@, 1) == 'm');
        assert(sym(foo@, 2) == '9');
        assert(sym(foo@, 3) == 'v');
    }
    assert(r@ =~= seq!['Z', 'm', '9', 'v']);
    // "foob" is "Zm9vYg==".
    let foob: [u8; 4] = [102, 111, 111, 98];
    let r = base64(&foob);
    proof {
        assert(group(foob@, 0) == 102 * 65536 + 111 * 256 + 111);
        assert(group(foob@, 1) == 98 * 65536);
        assert(sym(foob@, 0) == 'Z');
        assert(sym(foob@, 1) == 'm');
        assert(sym(foob@, 2) == '9');
        assert(sym(foob@, 3) == 'v');
        assert(sym(foob@, 4) == 'Y');
        assert(sym(foob@, 5) == 'g');
        assert(sym(foob@, 6) == '=');
        assert(sym(foob@, 7) == '=');
    }
    assert(r@ =~= seq!['Z', 'm', '9', 'v', 'Y', 'g', '=', '=']);
    // 0xfb 0xff 0xbf uses the last two digits: "+/+/".
    let top: [u8; 3] = [0xfb, 0xff, 0xbf];
    let r = base64(&top);
    proof {
        assert(group(top@, 0) == 0xfb * 65536 + 0xff * 256 + 0xbf);
        assert(sym(top@, 0) == '+');
        assert(sym(top@, 1) == '/');
        assert(sym(top@, 2) == '+');
        assert(sym(top@, 3) == '/');
    }
    assert(r@ =~= seq!['+', '/', '+', '/']);
}

}
