// The runner inserts the production body of crates/asagiri/src/share/basic_auth_payload.rs,
// adding only the loop invariants and proof steps from asagiri-share-basic-auth-payload-*.txt.
use vstd::prelude::*;

verus! {

/// A space or a tab.
spec fn ws(c: u8) -> bool {
    c == 32 || c == 9
}

/// `basic` in any ASCII case at h[k..k + 5].
spec fn basic_at(h: Seq<u8>, k: int) -> bool {
    &&& 0 <= k && k + 5 <= h.len()
    &&& (h[k] == 66 || h[k] == 98)
    &&& (h[k + 1] == 65 || h[k + 1] == 97)
    &&& (h[k + 2] == 83 || h[k + 2] == 115)
    &&& (h[k + 3] == 73 || h[k + 3] == 105)
    &&& (h[k + 4] == 67 || h[k + 4] == 99)
}

/// h[a..b] is the payload of a Basic credential (some framing exists).
spec fn payload_at(h: Seq<u8>, a: int, b: int) -> bool {
    exists|k: int| #[trigger] framed(h, k, a, b)
}

/// h is k spaces or tabs, `basic` in any case, at least one space or tab up to a,
/// the payload h[a..b] (starting and ending with neither), then only spaces or tabs.
spec fn framed(h: Seq<u8>, k: int, a: int, b: int) -> bool {
    &&& 0 <= k && k + 5 < a && a < b && b <= h.len()
    &&& forall|j: int| 0 <= j < k ==> ws(#[trigger] h[j])
    &&& basic_at(h, k)
    &&& forall|j: int| k + 5 <= j < a ==> ws(#[trigger] h[j])
    &&& !ws(h[a]) && !ws(h[b - 1])
    &&& forall|j: int| b <= j < h.len() ==> ws(#[trigger] h[j])
}

/// The facts the four scans establish pin every framing to the scanned positions.
proof fn lemma_framing_unique(h: Seq<u8>, start: int, end: int, split: int, k: int, a: int, b: int)
    requires
        0 <= start <= end <= h.len(),
        forall|j: int| 0 <= j < start ==> ws(#[trigger] h[j]),
        start == h.len() || !ws(h[start]),
        forall|j: int| end <= j < h.len() ==> ws(#[trigger] h[j]),
        end == start || !ws(h[end - 1]),
        start <= split <= end,
        forall|j: int| start <= j < split ==> !ws(#[trigger] h[j]),
        split == end || ws(h[split]),
        framed(h, k, a, b),
    ensures
        k == start, b == end, split == k + 5,
{
    if k < start {
        assert(ws(h[k]));
    }
    if k > start {
        assert(ws(h[start]));
    }
    assert(k == start);
    if b < end {
        assert(ws(h[end - 1]));
    }
    if b > end {
        assert(ws(h[b - 1]));
    }
    assert(b == end);
    if split < k + 5 {
        assert(ws(h[split]));
    }
    if split > k + 5 {
        assert(!ws(h[k + 5]));
    }
}

fn basic_auth_payload(h: &[u8]) -> (result: Option<(usize, usize)>)
    ensures
        result matches Some(p) ==> payload_at(h@, p.0 as int, p.1 as int),
        result is None ==> forall|k: int, a: int, b: int| !framed(h@, k, a, b),
        result matches Some(p) ==>
            forall|k: int, a: int, b: int| framed(h@, k, a, b) ==> a == p.0 && b == p.1,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "Basic YQ==" with surrounding tabs and spaces: "\t Basic \t YQ== \t".
    let h: [u8; 16] = [9, 32, 66, 97, 115, 105, 99, 32, 9, 32, 89, 81, 61, 61, 32, 9];
    let r = basic_auth_payload(&h);
    proof {
        assert(framed(h@, 2, 10, 14));
    }
    assert(r == Some((10usize, 14usize)));
    // "bAsIc x"
    let mixed: [u8; 7] = [98, 65, 115, 73, 99, 32, 120];
    let r = basic_auth_payload(&mixed);
    proof {
        assert(framed(mixed@, 0, 6, 7));
    }
    assert(r == Some((6usize, 7usize)));
    // "Basic " has no payload.
    let bare: [u8; 6] = [66, 97, 115, 105, 99, 32];
    let r = basic_auth_payload(&bare);
    assert(r is None);
    // "Bearer x"
    let bearer: [u8; 8] = [66, 101, 97, 114, 101, 114, 32, 120];
    let r = basic_auth_payload(&bearer);
    assert(r is None);
    // "Basicx y": the scheme is longer than basic.
    let longer: [u8; 8] = [66, 97, 115, 105, 99, 120, 32, 121];
    let r = basic_auth_payload(&longer);
    assert(r is None);
    let empty: [u8; 0] = [];
    let r = basic_auth_payload(&empty);
    assert(r is None);
}

}
