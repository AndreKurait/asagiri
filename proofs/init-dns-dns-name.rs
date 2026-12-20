use vstd::prelude::*;

verus! {

// The bytes a label may hold: ASCII letters, digits, '-' and '_'.
spec fn allowed(b: u8) -> bool {
    (b'a' <= b <= b'z') || (b'A' <= b <= b'Z') || (b'0' <= b <= b'9') || b == b'-' || b == b'_'
}

// The length of the label that ends at position i: the bytes since the last
// dot before i (or since the start).
spec fn run(s: Seq<u8>, i: int) -> int
    decreases i,
{
    if i <= 0 {
        0
    } else if s[i - 1] == b'.' {
        0
    } else {
        run(s, i - 1) + 1
    }
}

// A DNS name: at most 253 bytes, only label bytes and dots, every label
// (ending at a dot or at the end) 1 to 63 bytes long.
spec fn dns_name(s: Seq<u8>) -> bool {
    &&& s.len() <= 253
    &&& forall|i: int| 0 <= i < s.len() ==> #[trigger] s[i] == b'.' || allowed(s[i])
    &&& forall|i: int| 0 <= i <= s.len() ==> #[trigger] run(s, i) <= 63
    &&& forall|i: int| 0 <= i <= s.len() && (i == s.len() || s[i] == b'.') ==> #[trigger] run(s, i) >= 1
}

proof fn lemma_run_without_dots(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
        forall|j: int| 0 <= j < i ==> #[trigger] s[j] != b'.',
    ensures
        run(s, i) == i,
    decreases i,
{
    if i > 0 {
        lemma_run_without_dots(s, i - 1);
    }
}

fn dns_name_bytes(n: &[u8]) -> (result: bool)
    ensures
        result == dns_name(n@),
        result ==> n@.len() > 0 && n@[0] != b'.' && n@[n@.len() - 1] != b'.',
        result ==> forall|i: int| 0 <= i < n@.len() ==> #[trigger] n@[i] == b'.' || allowed(n@[i]),
        n@.len() > 253 ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let web: [u8; 3] = [b'w', b'e', b'b'];
    proof {
        reveal_with_fuel(run, 4);
        assert(run(web@, 3) == 3);
    }
    let r = dns_name_bytes(&web);
    assert(r);
    let ab: [u8; 3] = [b'a', b'.', b'b'];
    proof {
        reveal_with_fuel(run, 4);
        assert(run(ab@, 1) == 1 && run(ab@, 3) == 1);
    }
    let r = dns_name_bytes(&ab);
    assert(r);
    let mixed: [u8; 7] = [b'm', b'y', b'_', b'd', b'b', b'-', b'1'];
    proof {
        reveal_with_fuel(run, 8);
        assert(run(mixed@, 7) == 7);
    }
    let r = dns_name_bytes(&mixed);
    assert(r);

    let empty: [u8; 0] = [];
    let r = dns_name_bytes(&empty);
    assert(run(empty@, 0) == 0);
    assert(!r);
    let dot: [u8; 1] = [b'.'];
    let r = dns_name_bytes(&dot);
    assert(run(dot@, 0) == 0);
    assert(!r);
    let trailing: [u8; 2] = [b'a', b'.'];
    let r = dns_name_bytes(&trailing);
    assert(run(trailing@, 2) == 0);
    assert(!r);
    let leading: [u8; 2] = [b'.', b'a'];
    let r = dns_name_bytes(&leading);
    assert(run(leading@, 0) == 0);
    assert(!r);
    let doubled: [u8; 4] = [b'a', b'.', b'.', b'b'];
    let r = dns_name_bytes(&doubled);
    assert(run(doubled@, 2) == 0);
    assert(!r);
    let space: [u8; 3] = [b'a', b' ', b'b'];
    let r = dns_name_bytes(&space);
    assert(!allowed(space@[1]) && space@[1] != b'.');
    assert(!r);
    let slash: [u8; 3] = [b'a', b'/', b'b'];
    let r = dns_name_bytes(&slash);
    assert(!allowed(slash@[1]) && slash@[1] != b'.');
    assert(!r);
    // A byte of a multibyte UTF-8 character is never a label byte.
    let accent: [u8; 2] = [0xc3, 0xa9];
    let r = dns_name_bytes(&accent);
    assert(!allowed(accent@[0]) && accent@[0] != b'.');
    assert(!r);

    // A label of 63 bytes is accepted, 64 refused.
    let label63 = [b'a'; 63];
    proof {
        assert forall|i: int| 0 <= i <= 63 implies #[trigger] run(label63@, i) == i by {
            lemma_run_without_dots(label63@, i);
        }
    }
    let r = dns_name_bytes(&label63);
    assert(r);
    let label64 = [b'a'; 64];
    proof {
        lemma_run_without_dots(label64@, 64);
    }
    let r = dns_name_bytes(&label64);
    assert(!r);

    // 253 bytes are accepted, 254 refused.
    let mut name: Vec<u8> = Vec::new();
    let mut k = 0usize;
    while k < 253
        invariant
            k <= 253,
            name@.len() == k,
            forall|j: int| 0 <= j < k ==> #[trigger] name@[j] == if j % 2 == 0 { b'a' } else { b'.' },
        decreases 253 - k,
    {
        if k % 2 == 0 {
            name.push(b'a');
        } else {
            name.push(b'.');
        }
        k += 1;
    }
    proof {
        assert forall|i: int| 0 <= i <= 253 implies #[trigger] run(name@, i) == i % 2 by {
            if i > 0 {
                if i % 2 == 0 {
                    assert(name@[i - 1] == b'.');
                } else if i > 1 {
                    assert(name@[i - 1] == b'a');
                    assert(name@[i - 2] == b'.');
                    reveal_with_fuel(run, 2);
                } else {
                    reveal_with_fuel(run, 2);
                }
            }
        }
        assert forall|i: int| 0 <= i < 253 implies #[trigger] name@[i] == b'.' || allowed(name@[i]) by {
            assert(name@[i] == if i % 2 == 0 { b'a' } else { b'.' });
        }
        assert forall|i: int| 0 <= i <= 253 && (i == 253 || name@[i] == b'.') implies #[trigger] run(name@, i) >= 1 by {
            if i < 253 {
                assert(name@[i] == if i % 2 == 0 { b'a' } else { b'.' });
            }
        }
    }
    let r = dns_name_bytes(name.as_slice());
    assert(r);
    name.push(b'a');
    let r = dns_name_bytes(name.as_slice());
    assert(!r);
}

}
