use vstd::prelude::*;
use vstd::utf8::*;

verus! {

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    encode_utf8(s@)
}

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

spec fn public_name(s: Seq<u8>) -> bool {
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

// The loops do not change the bytes `s` is read as, so what is known about
// them before the loop holds inside it.
#[verifier::loop_isolation(false)]
fn public_host(s: &str) -> (result: bool)
    ensures
        result == public_name(utf8(s)),
        result ==> utf8(s).len() <= 253,
        result ==> has_dot(utf8(s)),
        result ==> every_label_valid(utf8(s)),
        result ==> last_label_valid(utf8(s)),
        result ==> !under_home_arpa(utf8(s)),
{
/* EXECUTABLE_BODY */
}

fn witness_name() {
    proof {
        reveal_strlit("ab.cd");
        is_ascii_chars_encode_utf8("ab.cd"@);
        lemma_next_dot_is(utf8("ab.cd"), 0, 2);
        lemma_next_dot_is(utf8("ab.cd"), 3, 5);
        assert(utf8("ab.cd").subrange(0, 2) =~= seq![97u8, 98u8]);
        assert(utf8("ab.cd").subrange(3, 5) =~= seq![99u8, 100u8]);
        assert(forall|i: int| #[trigger] label_start(utf8("ab.cd"), i) ==> i == 0 || i == 3);
        assert(utf8("ab.cd")[2] == 46);
    }
    let result = public_host("ab.cd");
    assert(result);
}

fn witness_idn() {
    proof {
        reveal_strlit("a.xn--p1");
        is_ascii_chars_encode_utf8("a.xn--p1"@);
        lemma_next_dot_is(utf8("a.xn--p1"), 0, 1);
        lemma_next_dot_is(utf8("a.xn--p1"), 2, 8);
        assert(utf8("a.xn--p1").subrange(0, 1) =~= seq![97u8]);
        assert(utf8("a.xn--p1").subrange(2, 8) =~= seq![120u8, 110u8, 45u8, 45u8, 112u8, 49u8]);
        assert(utf8("a.xn--p1").subrange(2, 8).subrange(0, 4) =~= xn());
        assert(forall|i: int| #[trigger] label_start(utf8("a.xn--p1"), i) ==> i == 0 || i == 2);
        assert(utf8("a.xn--p1")[1] == 46);
    }
    let result = public_host("a.xn--p1");
    assert(result);
}

fn witness_single() {
    proof {
        reveal_strlit("localhost");
        is_ascii_chars_encode_utf8("localhost"@);
    }
    let result = public_host("localhost");
    assert(!result);
}

fn witness_lan_name() {
    proof {
        reveal_strlit("a.lan");
        is_ascii_chars_encode_utf8("a.lan"@);
        lemma_next_dot_is(utf8("a.lan"), 2, 5);
        assert(utf8("a.lan").subrange(2, 5) =~= lan());
        assert(label_start(utf8("a.lan"), 2));
    }
    let result = public_host("a.lan");
    assert(!result);
}

fn witness_arpa() {
    proof {
        reveal_strlit("x.home.arpa");
        is_ascii_chars_encode_utf8("x.home.arpa"@);
        assert(utf8("x.home.arpa").subrange(1, 11) =~= seq![46u8] + home_arpa());
    }
    let result = public_host("x.home.arpa");
    assert(!result);
}

fn witness_hyphen() {
    proof {
        reveal_strlit("-a.cd");
        is_ascii_chars_encode_utf8("-a.cd"@);
        lemma_next_dot_is(utf8("-a.cd"), 0, 2);
        assert(label_start(utf8("-a.cd"), 0));
    }
    let result = public_host("-a.cd");
    assert(!result);
}

fn witness_ip() {
    proof {
        reveal_strlit("a.b1");
        is_ascii_chars_encode_utf8("a.b1"@);
        lemma_next_dot_is(utf8("a.b1"), 2, 4);
        assert(utf8("a.b1").subrange(2, 4) =~= seq![98u8, 49u8]);
        assert(label_start(utf8("a.b1"), 2));
    }
    let result = public_host("a.b1");
    assert(!result);
}

fn witness_dots() {
    proof {
        reveal_strlit("a..b");
        is_ascii_chars_encode_utf8("a..b"@);
        lemma_next_dot_is(utf8("a..b"), 2, 2);
        assert(label_start(utf8("a..b"), 2));
    }
    let result = public_host("a..b");
    assert(!result);
}

fn witness_lh4() {
    proof {
        reveal_strlit("localhost4.cd");
        is_ascii_chars_encode_utf8("localhost4.cd"@);
        lemma_next_dot_is(utf8("localhost4.cd"), 0, 10);
        assert(utf8("localhost4.cd").subrange(0, 10) =~= localhost().push(52u8));
        assert(label_start(utf8("localhost4.cd"), 0));
    }
    let result = public_host("localhost4.cd");
    assert(!result);
}

fn witness_long() {
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    let result = public_host("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    assert(!result);
}


fn main() {
    witness_name();
    witness_idn();
    witness_single();
    witness_lan_name();
    witness_arpa();
    witness_hyphen();
    witness_ip();
    witness_dots();
    witness_lh4();
    witness_long();
    proof {
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
    }
    let result = public_host("");
    assert(!result);
}

}
