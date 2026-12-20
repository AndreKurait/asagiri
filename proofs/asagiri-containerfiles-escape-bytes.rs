use vstd::prelude::*;

verus! {

/// A byte that the archive URL's path value carries as it is: an ASCII letter or digit, or `-`, `.`, `_`, `~`, `/`.
spec fn kept(b: u8) -> bool {
    (48 <= b <= 57) || (65 <= b <= 90) || (97 <= b <= 122) || b == 45 || b == 46 || b == 95 || b == 126 || b == 47
}

/// The uppercase hex digit for a value 0 to 15.
spec fn hex_digit(d: int) -> u8 {
    if d < 10 { (48 + d) as u8 } else { (55 + d) as u8 }
}

/// The value of an uppercase hex digit.
spec fn hex_value(c: u8) -> int {
    if 48 <= c <= 57 { c as int - 48 } else { c as int - 55 }
}

/// What one input byte becomes.
spec fn escape_byte(b: u8) -> Seq<u8> {
    if kept(b) {
        seq![b]
    } else {
        seq![37u8, hex_digit(b as int / 16), hex_digit(b as int % 16)]
    }
}

/// The escaped form of a whole byte string: each byte's form, in order.
spec fn escape(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() == 0 {
        Seq::<u8>::empty()
    } else {
        escape(s.drop_last()) + escape_byte(s.last())
    }
}

/// Percent-decoding read from the end: three bytes starting with `%` are one escaped byte, any other byte is itself.
spec fn unescape(t: Seq<u8>) -> Seq<u8>
    decreases t.len(),
{
    if t.len() == 0 {
        Seq::<u8>::empty()
    } else if t.len() >= 3 && t[t.len() - 3] == 37u8 {
        unescape(t.subrange(0, t.len() - 3)).push((hex_value(t[t.len() - 2]) * 16 + hex_value(t[t.len() - 1])) as u8)
    } else {
        unescape(t.drop_last()).push(t.last())
    }
}

/// Every byte of an escaped string is kept or `%`.
proof fn lemma_escape_safe(s: Seq<u8>)
    ensures
        forall|i: int| 0 <= i < escape(s).len() ==> kept(#[trigger] escape(s)[i]) || escape(s)[i] == 37u8,
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_escape_safe(s.drop_last());
        let b = s.last();
        let tail = escape_byte(b);
        assert forall|i: int| 0 <= i < tail.len() implies kept(#[trigger] tail[i]) || tail[i] == 37u8 by {
            if !kept(b) {
                assert(0 <= b as int / 16 < 16);
                assert(0 <= b as int % 16 < 16);
            }
        }
        let prefix = escape(s.drop_last());
        assert forall|i: int| 0 <= i < escape(s).len() implies kept(#[trigger] escape(s)[i]) || escape(s)[i] == 37u8 by {
            if i < prefix.len() {
                assert(escape(s)[i] == prefix[i]);
            } else {
                assert(escape(s)[i] == tail[i - prefix.len()]);
            }
        }
    }
}

/// Neither of the last two bytes of an escaped string is `%`.
proof fn lemma_escape_tail(s: Seq<u8>)
    ensures
        escape(s).len() >= 1 ==> escape(s)[escape(s).len() - 1] != 37u8,
        escape(s).len() >= 2 ==> escape(s)[escape(s).len() - 2] != 37u8,
        s.len() == 0 <==> escape(s).len() == 0,
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_escape_tail(s.drop_last());
        let b = s.last();
        let prefix = escape(s.drop_last());
        let e = escape(s);
        assert(e == prefix + escape_byte(b));
        if !kept(b) {
            assert(0 <= b as int / 16 < 16);
            assert(0 <= b as int % 16 < 16);
            assert(e[e.len() - 1] == hex_digit(b as int % 16));
            assert(e[e.len() - 2] == hex_digit(b as int / 16));
        } else {
            assert(e[e.len() - 1] == b);
            if e.len() >= 2 {
                assert(e[e.len() - 2] == prefix[prefix.len() - 1]);
            }
        }
    }
}

/// Decoding an escaped string gives back the input, so two different paths never escape alike.
proof fn lemma_unescape_escape(s: Seq<u8>)
    ensures
        unescape(escape(s)) == s,
    decreases s.len(),
{
    if s.len() > 0 {
        let rest = s.drop_last();
        let b = s.last();
        lemma_unescape_escape(rest);
        lemma_escape_tail(rest);
        let prefix = escape(rest);
        let t = escape(s);
        assert(t == prefix + escape_byte(b));
        if kept(b) {
            assert(t.len() == prefix.len() + 1);
            if t.len() >= 3 {
                assert(t[t.len() - 3] == prefix[prefix.len() - 2]);
            }
            assert(t.drop_last() =~= prefix);
            assert(t.last() == b);
        } else {
            assert(0 <= b as int / 16 < 16);
            assert(0 <= b as int % 16 < 16);
            assert(t.len() == prefix.len() + 3);
            assert(t[t.len() - 3] == 37u8);
            assert(t.subrange(0, t.len() - 3) =~= prefix);
            assert(hex_value(t[t.len() - 2]) == b as int / 16);
            assert(hex_value(t[t.len() - 1]) == b as int % 16);
            assert((b as int / 16) * 16 + b as int % 16 == b as int);
        }
        assert(rest.push(b) =~= s);
    }
}

fn escape_bytes(s: &[u8]) -> (result: Vec<u8>)
    ensures
        result@ == escape(s@),
        unescape(result@) == s@,
        forall|i: int| 0 <= i < result@.len() ==> kept(#[trigger] result@[i]) || result@[i] == 37u8,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = escape_bytes(&empty);
    assert(r@.len() == 0);
    // "/a~Z9-_." stays as it is
    let kept_bytes: [u8; 8] = [47, 97, 126, 90, 57, 45, 95, 46];
    let r = escape_bytes(&kept_bytes);
    assert(r@ =~= seq![47u8, 97, 126, 90, 57, 45, 95, 46]) by {
        reveal_with_fuel(escape, 9);
        assert(kept_bytes@.drop_last().drop_last().drop_last().drop_last().drop_last().drop_last().drop_last().drop_last() =~= Seq::<u8>::empty());
    }
    // " " gives "%20", "|" gives "%7C", "?" gives "%3F", "%" gives "%25"
    let space: [u8; 1] = [32];
    let r = escape_bytes(&space);
    assert(r@ =~= seq![37u8, 50, 48]) by {
        assert(space@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(space@) == escape(space@.drop_last()) + escape_byte(32u8));
    }
    let bar: [u8; 1] = [124];
    let r = escape_bytes(&bar);
    assert(r@ =~= seq![37u8, 55, 67]) by {
        assert(bar@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(bar@) == escape(bar@.drop_last()) + escape_byte(124u8));
    }
    let question: [u8; 1] = [63];
    let r = escape_bytes(&question);
    assert(r@ =~= seq![37u8, 51, 70]) by {
        assert(question@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(question@) == escape(question@.drop_last()) + escape_byte(63u8));
    }
    let percent: [u8; 1] = [37];
    let r = escape_bytes(&percent);
    assert(r@ =~= seq![37u8, 50, 53]) by {
        assert(percent@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(percent@) == escape(percent@.drop_last()) + escape_byte(37u8));
    }
    // the byte 0xFF gives "%FF", NUL gives "%00"
    let top: [u8; 1] = [255];
    let r = escape_bytes(&top);
    assert(r@ =~= seq![37u8, 70, 70]) by {
        assert(top@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(top@) == escape(top@.drop_last()) + escape_byte(255u8));
    }
    let nul: [u8; 1] = [0];
    let r = escape_bytes(&nul);
    assert(r@ =~= seq![37u8, 48, 48]) by {
        assert(nul@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(nul@) == escape(nul@.drop_last()) + escape_byte(0u8));
    }
    // "/a b" gives "/a%20b"
    let ab: [u8; 4] = [47, 97, 32, 98];
    let r = escape_bytes(&ab);
    assert(r@ =~= seq![47u8, 97, 37, 50, 48, 98]) by {
        reveal_with_fuel(escape, 5);
        assert(ab@.drop_last().drop_last().drop_last().drop_last() =~= Seq::<u8>::empty());
        assert(ab@.drop_last().drop_last().drop_last() =~= seq![47u8]);
        assert(ab@.drop_last().drop_last() =~= seq![47u8, 97]);
        assert(ab@.drop_last() =~= seq![47u8, 97, 32]);
    }
}

}
