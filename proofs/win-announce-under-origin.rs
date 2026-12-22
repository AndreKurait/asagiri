use vstd::prelude::*;

verus! {

/// A byte of a picture's path: an ASCII letter or digit, or one of `- . _ /`.
spec fn path_byte(b: u8) -> bool {
    (48 <= b <= 57) || (65 <= b <= 90) || (97 <= b <= 122) || b == 45 || b == 46 || b == 95 || b == 47
}

/// Bytes `i` and `i + 1` are both `.`.
spec fn dot_pair(s: Seq<u8>, i: int) -> bool {
    0 <= i && i + 1 < s.len() && s[i] == 46u8 && s[i + 1] == 46u8
}

/// `src` is the feed's origin (its first `k` bytes), `/`, and a nonempty plain path.
spec fn under(src: Seq<u8>, feed: Seq<u8>, k: int) -> bool {
    0 < k <= feed.len() && k + 2 <= src.len()
        && (forall|i: int| 0 <= i < k ==> #[trigger] src[i] == feed[i])
        && src[k] == 47u8
        && (forall|j: int| k < j < src.len() ==> path_byte(#[trigger] src[j]))
        && !(exists|j: int| k < j && #[trigger] dot_pair(src, j))
}

fn under_origin(src: &[u8], feed: &[u8], origin: usize) -> (result: bool)
    ensures
        result == under(src@, feed@, origin as int),
        origin == 0 ==> !result,
        result ==> forall|i: int| 0 <= i < origin ==> #[trigger] src@[i] == feed@[i],
        result ==> src@[origin as int] == 47u8 && origin + 1 < src@.len(),
        result ==> forall|j: int| origin < j < src@.len() ==> (#[trigger] src@[j]) != 63u8 && src@[j] != 64u8
            && src@[j] != 37u8 && src@[j] != 92u8 && src@[j] != 35u8 && src@[j] != 58u8,
        (exists|j: int| origin < j && #[trigger] dot_pair(src@, j)) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // feed "https://u/x.json" (origin 9), src "https://u/a.png"
    let feed: [u8; 16] = [104, 116, 116, 112, 115, 58, 47, 47, 117, 47, 120, 46, 106, 115, 111, 110];
    let good: [u8; 15] = [104, 116, 116, 112, 115, 58, 47, 47, 117, 47, 97, 46, 112, 110, 103];
    assert forall|j: int| 9 < j < 15 implies path_byte(#[trigger] good@[j]) by {}
    assert forall|j: int| !(9 < j && #[trigger] dot_pair(good@, j)) by {}
    let r = under_origin(&good, &feed, 9);
    assert(r);
    // "https://u/x" with origin 0: no origin, nothing is under it
    let r = under_origin(&good, &feed, 0);
    assert(!r);
    // "https://u/": nothing after the slash
    let root: [u8; 10] = [104, 116, 116, 112, 115, 58, 47, 47, 117, 47];
    let r = under_origin(&root, &feed, 9);
    assert(!r);
    // "https://u/x" is one byte of path
    let one: [u8; 11] = [104, 116, 116, 112, 115, 58, 47, 47, 117, 47, 120];
    let r = under_origin(&one, &feed, 9);
    assert(r);
    // "https://uv/a": a host that only starts with the feed's
    let longer: [u8; 12] = [104, 116, 116, 112, 115, 58, 47, 47, 117, 118, 47, 97];
    let r = under_origin(&longer, &feed, 9);
    assert(!r) by {
        assert(longer@[9] != 47u8);
    }
    // "https://w/a": another host
    let other: [u8; 11] = [104, 116, 116, 112, 115, 58, 47, 47, 119, 47, 97];
    let r = under_origin(&other, &feed, 9);
    assert(!r) by {
        assert(other@[8] != feed@[8]);
    }
    // "https://u/a/../b"
    let up: [u8; 16] = [104, 116, 116, 112, 115, 58, 47, 47, 117, 47, 97, 47, 46, 46, 47, 98];
    let r = under_origin(&up, &feed, 9);
    assert(!r) by {
        assert(dot_pair(up@, 12));
    }
    // "https://u/a?x"
    let query: [u8; 13] = [104, 116, 116, 112, 115, 58, 47, 47, 117, 47, 97, 63, 120];
    let r = under_origin(&query, &feed, 9);
    assert(!r) by {
        assert(!path_byte(query@[11]));
    }
    // "https://u/a." ends in one dot, which is fine
    let dot: [u8; 12] = [104, 116, 116, 112, 115, 58, 47, 47, 117, 47, 97, 46];
    assert forall|j: int| 9 < j < 12 implies path_byte(#[trigger] dot@[j]) by {}
    assert forall|j: int| !(9 < j && #[trigger] dot_pair(dot@, j)) by {}
    let r = under_origin(&dot, &feed, 9);
    assert(r);
    // an origin longer than the feed
    let r = under_origin(&good, &feed, 17);
    assert(!r);
}

}
