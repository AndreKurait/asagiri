use vstd::prelude::*;

verus! {

spec fn localhost() -> Seq<u8> { seq![108u8, 111u8, 99u8, 97u8, 108u8, 104u8, 111u8, 115u8, 116u8] }
spec fn localdomain() -> Seq<u8> { seq![108u8, 111u8, 99u8, 97u8, 108u8, 100u8, 111u8, 109u8, 97u8, 105u8, 110u8] }
spec fn local() -> Seq<u8> { seq![108u8, 111u8, 99u8, 97u8, 108u8] }
spec fn internal() -> Seq<u8> { seq![105u8, 110u8, 116u8, 101u8, 114u8, 110u8, 97u8, 108u8] }
spec fn lan() -> Seq<u8> { seq![108u8, 97u8, 110u8] }
spec fn home() -> Seq<u8> { seq![104u8, 111u8, 109u8, 101u8] }
spec fn corp() -> Seq<u8> { seq![99u8, 111u8, 114u8, 112u8] }
spec fn xn() -> Seq<u8> { seq![120u8, 110u8, 45u8, 45u8] }
spec fn home_arpa() -> Seq<u8> { seq![104u8, 111u8, 109u8, 101u8, 46u8, 97u8, 114u8, 112u8, 97u8] }

/// a-z, 0-9 or '-'.
spec fn ldh(b: u8) -> bool {
    (97 <= b && b <= 122) || (48 <= b && b <= 57) || b == 45
}

/// a-z.
spec fn letter(b: u8) -> bool {
    97 <= b && b <= 122
}

/// A label begins at i: at the start or right after a dot.
spec fn label_start(s: Seq<u8>, i: int) -> bool {
    0 <= i <= s.len() && (i == 0 || s[i - 1] == 46)
}

/// Where the label that begins at i ends: the first dot at or after i, or the end.
spec fn next_dot(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if i >= s.len() { s.len() as int } else if s[i] == 46 { i } else { next_dot(s, i + 1) }
}

spec fn valid_label(l: Seq<u8>) -> bool {
    1 <= l.len() <= 63
        && (forall|k: int| 0 <= k < l.len() ==> ldh(#[trigger] l[k]))
        && l[0] != 45
        && l[l.len() - 1] != 45
        && l != localhost()
        && l != localhost().push(52u8)
        && l != localhost().push(54u8)
}

spec fn valid_tld(l: Seq<u8>) -> bool {
    ((l.len() >= 2 && forall|k: int| 0 <= k < l.len() ==> letter(#[trigger] l[k]))
        || (l.len() > 4 && l.subrange(0, 4) == xn() && forall|k: int| 4 <= k < l.len() ==> ldh(#[trigger] l[k])))
        && l != localdomain() && l != localhost() && l != local() && l != internal()
        && l != lan() && l != home() && l != corp()
}

spec fn has_dot(s: Seq<u8>) -> bool {
    exists|k: int| 0 <= k < s.len() && #[trigger] s[k] == 46
}

spec fn every_label_valid(s: Seq<u8>) -> bool {
    forall|i: int| #[trigger] label_start(s, i) ==> valid_label(s.subrange(i, next_dot(s, i)))
}

spec fn last_label_valid(s: Seq<u8>) -> bool {
    forall|i: int| #[trigger] label_start(s, i) && next_dot(s, i) == s.len() ==> valid_tld(s.subrange(i, s.len() as int))
}

spec fn under_home_arpa(s: Seq<u8>) -> bool {
    s == home_arpa() || (s.len() >= 10 && s.subrange(s.len() - 10, s.len() as int) == seq![46u8] + home_arpa())
}

spec fn public_host(s: Seq<u8>) -> bool {
    s.len() <= 253 && has_dot(s) && every_label_valid(s) && last_label_valid(s) && !under_home_arpa(s)
}

proof fn lemma_next_dot_is(s: Seq<u8>, a: int, e: int)
    requires
        0 <= a <= e <= s.len(),
        forall|k: int| a <= k < e ==> #[trigger] s[k] != 46,
        e == s.len() || s[e] == 46,
    ensures
        next_dot(s, a) == e,
    decreases e - a,
{
    if a < e {
        lemma_next_dot_is(s, a + 1, e);
    }
}

proof fn lemma_next_dot_bounds(s: Seq<u8>, a: int)
    requires
        0 <= a <= s.len(),
    ensures
        a <= next_dot(s, a) <= s.len(),
        next_dot(s, a) < s.len() ==> s[next_dot(s, a)] == 46,
        forall|k: int| a <= k < next_dot(s, a) ==> #[trigger] s[k] != 46,
    decreases s.len() - a,
{
    if a < s.len() && s[a] != 46 {
        lemma_next_dot_bounds(s, a + 1);
    }
}

/* EXECUTABLE_ITEMS */

fn public_plugin_host_bytes(s: &[u8]) -> (result: bool)
    ensures
        result == public_host(s@),
        result ==> s@.len() <= 253,
        result ==> has_dot(s@),
        result ==> every_label_valid(s@),
        result ==> last_label_valid(s@),
        result ==> !under_home_arpa(s@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let refused = public_plugin_host_bytes(&empty);
    assert(!refused);

    // Two labels: a public name.
    let name: [u8; 5] = [b'a', b'b', b'.', b'c', b'd'];
    proof {
        lemma_next_dot_is(name@, 0, 2);
        lemma_next_dot_is(name@, 3, 5);
        assert(name@.subrange(0, 2) =~= seq![97u8, 98u8]);
        assert(name@.subrange(3, 5) =~= seq![99u8, 100u8]);
        assert(forall|i: int| #[trigger] label_start(name@, i) ==> i == 0 || i == 3);
        assert(name@[2] == 46);
    }
    let ok = public_plugin_host_bytes(&name);
    assert(ok);

    // An IDN top level.
    let idn: [u8; 8] = [b'a', b'.', b'x', b'n', b'-', b'-', b'p', b'1'];
    proof {
        lemma_next_dot_is(idn@, 0, 1);
        lemma_next_dot_is(idn@, 2, 8);
        assert(idn@.subrange(0, 1) =~= seq![97u8]);
        assert(idn@.subrange(2, 8) =~= seq![120u8, 110u8, 45u8, 45u8, 112u8, 49u8]);
        assert(idn@.subrange(2, 8).subrange(0, 4) =~= xn());
        assert(forall|i: int| #[trigger] label_start(idn@, i) ==> i == 0 || i == 2);
        assert(idn@[1] == 46);
    }
    let ok = public_plugin_host_bytes(&idn);
    assert(ok);

    // One label only.
    let single: [u8; 9] = [b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't'];
    let refused = public_plugin_host_bytes(&single);
    assert(!refused);

    // A private top level.
    let lan_name: [u8; 5] = [b'a', b'.', b'l', b'a', b'n'];
    proof {
        lemma_next_dot_is(lan_name@, 2, 5);
        assert(lan_name@.subrange(2, 5) =~= lan());
        assert(label_start(lan_name@, 2));
    }
    let refused = public_plugin_host_bytes(&lan_name);
    assert(!refused);

    // Under home.arpa.
    let arpa: [u8; 11] = [b'x', b'.', b'h', b'o', b'm', b'e', b'.', b'a', b'r', b'p', b'a'];
    proof {
        assert(arpa@.subrange(1, 11) =~= seq![46u8] + home_arpa());
    }
    let refused = public_plugin_host_bytes(&arpa);
    assert(!refused);

    // A label that starts with '-'.
    let hyphen: [u8; 5] = [b'-', b'a', b'.', b'c', b'd'];
    proof {
        lemma_next_dot_is(hyphen@, 0, 2);
        assert(label_start(hyphen@, 0));
    }
    let refused = public_plugin_host_bytes(&hyphen);
    assert(!refused);

    // A digit in the top level, as in an IPv4 address.
    let ip: [u8; 4] = [b'a', b'.', b'b', b'1'];
    proof {
        lemma_next_dot_is(ip@, 2, 4);
        assert(ip@.subrange(2, 4) =~= seq![98u8, 49u8]);
        assert(label_start(ip@, 2));
    }
    let refused = public_plugin_host_bytes(&ip);
    assert(!refused);

    // An empty label.
    let dots: [u8; 4] = [b'a', b'.', b'.', b'b'];
    proof {
        lemma_next_dot_is(dots@, 2, 2);
        assert(label_start(dots@, 2));
    }
    let refused = public_plugin_host_bytes(&dots);
    assert(!refused);

    // A localhost4 label.
    let lh4: [u8; 13] = [b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't', b'4', b'.', b'c', b'd'];
    proof {
        lemma_next_dot_is(lh4@, 0, 10);
        assert(lh4@.subrange(0, 10) =~= localhost().push(52u8));
        assert(label_start(lh4@, 0));
    }
    let refused = public_plugin_host_bytes(&lh4);
    assert(!refused);

    // 254 bytes are too long.
    let long: [u8; 254] = [b'a'; 254];
    let refused = public_plugin_host_bytes(&long);
    assert(!refused);
}

}
