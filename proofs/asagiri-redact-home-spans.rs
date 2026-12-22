use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// ASCII lower case: A-Z to a-z, every other byte as it is.
spec fn lower(c: u8) -> int {
    if 65 <= c <= 90 { c + 32 } else { c as int }
}

/// The bytes are equal, or (when `any_case`) equal ignoring ASCII case.
spec fn same(x: u8, y: u8, any_case: bool) -> bool {
    if any_case { lower(x) == lower(y) } else { x == y }
}

/// `h` occurs in `s` at `i`.
spec fn occurs(s: Seq<u8>, h: Seq<u8>, i: int, any_case: bool) -> bool {
    &&& 0 <= i && i + h.len() <= s.len()
    &&& forall|k: int| 0 <= k < h.len() ==> same(s[i + k], #[trigger] h[k], any_case)
}

/// A byte that would continue a longer name: an ASCII letter, digit, `_`,
/// `-` or `.`.
spec fn name_byte(c: u8) -> bool {
    (97 <= c <= 122) || (65 <= c <= 90) || (48 <= c <= 57) || c == 95 || c == 45 || c == 46
}

/// The path ends at `end`: the text ends there or a non-name byte follows.
spec fn border(s: Seq<u8>, end: int) -> bool {
    end == s.len() || !name_byte(s[end])
}

/// The starts taken from `i` on: at the first occurrence at or after `i`,
/// take it when a border follows, and go on after it either way.
spec fn homes(s: Seq<u8>, h: Seq<u8>, any_case: bool, i: int) -> Seq<usize>
    decreases s.len() - i,
{
    if h.len() == 0 || i < 0 || i + h.len() > s.len() {
        Seq::empty()
    } else if occurs(s, h, i, any_case) {
        if border(s, i + h.len()) {
            seq![i as usize] + homes(s, h, any_case, i + h.len())
        } else {
            homes(s, h, any_case, i + h.len())
        }
    } else {
        homes(s, h, any_case, i + 1)
    }
}

/// Every start from `i` on is an occurrence followed by a border, and
/// neighbours do not overlap.
spec fn good(s: Seq<u8>, h: Seq<u8>, any_case: bool, v: Seq<usize>, i: int) -> bool {
    &&& forall|k: int| 0 <= k < v.len() ==> i <= #[trigger] v[k] && occurs(s, h, v[k] as int, any_case) && border(s, v[k] + h.len())
    &&& forall|k: int| 0 < k < v.len() ==> v[k - 1] + h.len() <= #[trigger] v[k]
}

proof fn lemma_good(s: Seq<u8>, h: Seq<u8>, any_case: bool, i: int)
    requires
        0 <= i,
        s.len() <= usize::MAX,
    ensures
        good(s, h, any_case, homes(s, h, any_case, i), i),
    decreases s.len() - i,
{
    if h.len() > 0 && i + h.len() <= s.len() {
        if occurs(s, h, i, any_case) {
            let end = i + h.len();
            lemma_good(s, h, any_case, end);
            let rest = homes(s, h, any_case, end);
            if border(s, end) {
                let v = seq![i as usize] + rest;
                assert(homes(s, h, any_case, i) == v);
                assert forall|k: int| 0 <= k < v.len() implies i <= #[trigger] v[k] && occurs(s, h, v[k] as int, any_case) && border(s, v[k] + h.len()) by {
                    if k > 0 {
                        assert(v[k] == rest[k - 1]);
                    }
                }
                assert forall|k: int| 0 < k < v.len() implies v[k - 1] + h.len() <= #[trigger] v[k] by {
                    assert(v[k] == rest[k - 1]);
                    if k > 1 {
                        assert(v[k - 1] == rest[k - 2]);
                    }
                }
            } else {
                assert(homes(s, h, any_case, i) == rest);
            }
        } else {
            lemma_good(s, h, any_case, i + 1);
        }
    }
}

/// The loop's test of one byte pair is `same`.
proof fn lemma_same(x: u8, y: u8, any_case: bool)
    ensures
        (x == y || (any_case && (x | 0x20) == (y | 0x20) && 97 <= (y | 0x20) <= 122)) == same(x, y, any_case),
{
    assert((x == y || ((x | 0x20) == (y | 0x20) && 97 <= (y | 0x20) && (y | 0x20) <= 122)) == (
        (if 65 <= x && x <= 90 { (x + 32) as u8 } else { x }) == (if 65 <= y && y <= 90 { (y + 32) as u8 } else { y })
    )) by (bit_vector);
    assert(lower(x) == (if 65 <= x && x <= 90 { (x + 32) as u8 } else { x }) as int);
    assert(lower(y) == (if 65 <= y && y <= 90 { (y + 32) as u8 } else { y }) as int);
}

fn home_spans(s: &[u8], home: &[u8], any_case: bool) -> (result: Vec<usize>)
    ensures
        result@ == homes(s@, home@, any_case, 0),
        good(s@, home@, any_case, result@, 0),
        home@.len() == 0 ==> result@.len() == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "x/ab/a" with "/a": the first is part of "/ab", the second is whole.
    let s: [u8; 6] = [120, 47, 97, 98, 47, 97];
    let h: [u8; 2] = [47, 97];
    let r = home_spans(&s, &h, false);
    proof {
        assert(h@[0] == 47u8 && h@[1] == 97u8);
        assert(!occurs(s@, h@, 0, false));
        assert(occurs(s@, h@, 1, false));
        assert(!border(s@, 3));
        assert(!occurs(s@, h@, 3, false));
        assert(occurs(s@, h@, 4, false));
        assert(homes(s@, h@, false, 6) == Seq::<usize>::empty());
        assert(homes(s@, h@, false, 4) == seq![4usize] + homes(s@, h@, false, 6));
        assert(homes(s@, h@, false, 4) =~= seq![4usize]);
        assert(homes(s@, h@, false, 3) == homes(s@, h@, false, 4));
        assert(homes(s@, h@, false, 1) == homes(s@, h@, false, 3));
        assert(homes(s@, h@, false, 0) == homes(s@, h@, false, 1));
    }
    assert(r@ == seq![4usize]);
    // "/A/" with "/a": found only when ignoring case.
    let t: [u8; 3] = [47, 65, 47];
    let r = home_spans(&t, &h, true);
    proof {
        assert(h@[0] == 47u8 && h@[1] == 97u8);
        assert(occurs(t@, h@, 0, true));
        assert(border(t@, 2));
        assert(homes(t@, h@, true, 2) == Seq::<usize>::empty());
        assert(homes(t@, h@, true, 0) == seq![0usize]);
    }
    assert(r@ == seq![0usize]);
    let r = home_spans(&t, &h, false);
    proof {
        assert(h@[0] == 47u8 && h@[1] == 97u8);
        assert(!occurs(t@, h@, 0, false));
        assert(!occurs(t@, h@, 1, false));
        assert(homes(t@, h@, false, 2) == Seq::<usize>::empty());
        assert(homes(t@, h@, false, 1) == homes(t@, h@, false, 2));
        assert(homes(t@, h@, false, 0) == homes(t@, h@, false, 1));
    }
    assert(r@ == Seq::<usize>::empty());
    // An empty home is found nowhere.
    let e: [u8; 0] = [];
    let r = home_spans(&t, &e, true);
    assert(r@.len() == 0);
}

/// "/a-" and "/a." are longer names; "/a_" too; "@" ("`" lowered) is not "`".
fn witness_borders() {
    let h: [u8; 2] = [47, 97];
    let s: [u8; 9] = [47, 97, 45, 47, 97, 46, 47, 97, 95];
    let r = home_spans(&s, &h, false);
    proof {
        assert(h@[0] == 47u8 && h@[1] == 97u8);
        assert(occurs(s@, h@, 0, false));
        assert(!border(s@, 2));
        assert(!occurs(s@, h@, 2, false));
        assert(occurs(s@, h@, 3, false));
        assert(!border(s@, 5));
        assert(!occurs(s@, h@, 5, false));
        assert(occurs(s@, h@, 6, false));
        assert(!border(s@, 8));
        assert(homes(s@, h@, false, 8) == Seq::<usize>::empty());
        assert(homes(s@, h@, false, 6) == homes(s@, h@, false, 8));
        assert(homes(s@, h@, false, 5) == homes(s@, h@, false, 6));
        assert(homes(s@, h@, false, 3) == homes(s@, h@, false, 5));
        assert(homes(s@, h@, false, 2) == homes(s@, h@, false, 3));
        assert(homes(s@, h@, false, 0) == homes(s@, h@, false, 2));
    }
    assert(r@ == Seq::<usize>::empty());
    let g: [u8; 1] = [96];
    let at: [u8; 1] = [64];
    let r = home_spans(&at, &g, true);
    proof {
        lemma_same(64, 96, true);
        assert(g@[0] == 96u8);
        assert(!occurs(at@, g@, 0, true));
        assert(homes(at@, g@, true, 1) == Seq::<usize>::empty());
        assert(homes(at@, g@, true, 0) == homes(at@, g@, true, 1));
    }
    assert(r@ == Seq::<usize>::empty());
}

}
