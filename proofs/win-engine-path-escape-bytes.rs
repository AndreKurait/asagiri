use vstd::prelude::*;

verus! {

/// A byte the engine's paths and queries carry as it is: an ASCII letter or digit, or one of `- . _ ~ : / @`.
spec fn unreserved(b: u8) -> bool {
    (48 <= b <= 57) || (65 <= b <= 90) || (97 <= b <= 122) || b == 45 || b == 46 || b == 95 || b == 126
        || b == 58 || b == 47 || b == 64
}

/// The uppercase hex digit for a value 0 to 15.
spec fn hex_digit(d: int) -> u8 {
    if d < 10 { (48 + d) as u8 } else { (55 + d) as u8 }
}

/// What one input byte becomes.
spec fn escape_byte(b: u8) -> Seq<u8> {
    if unreserved(b) {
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

/// Every byte of an escaped string is unreserved or `%`.
proof fn lemma_escape_safe(s: Seq<u8>)
    ensures
        forall|i: int| 0 <= i < escape(s).len() ==> unreserved(#[trigger] escape(s)[i]) || escape(s)[i] == 37u8,
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_escape_safe(s.drop_last());
        let b = s.last();
        let tail = escape_byte(b);
        assert forall|i: int| 0 <= i < tail.len() implies unreserved(#[trigger] tail[i]) || tail[i] == 37u8 by {
            if !unreserved(b) {
                assert(0 <= b as int / 16 < 16);
                assert(0 <= b as int % 16 < 16);
            }
        }
        let prefix = escape(s.drop_last());
        assert forall|i: int| 0 <= i < escape(s).len() implies unreserved(#[trigger] escape(s)[i]) || escape(s)[i] == 37u8 by {
            if i < prefix.len() {
                assert(escape(s)[i] == prefix[i]);
            } else {
                assert(escape(s)[i] == tail[i - prefix.len()]);
            }
        }
    }
}

fn path_escape_bytes(s: &[u8]) -> (result: Vec<u8>)
    ensures
        result@ == escape(s@),
        forall|i: int| 0 <= i < result@.len() ==> unreserved(#[trigger] result@[i]) || result@[i] == 37u8,
        s@.len() <= result@.len() <= 3 * s@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = path_escape_bytes(&empty);
    assert(r@.len() == 0);
    // "a~Z9-_." stays
    let kept: [u8; 7] = [97, 126, 90, 57, 45, 95, 46];
    let r = path_escape_bytes(&kept);
    assert(r@ =~= seq![97u8, 126, 90, 57, 45, 95, 46]) by {
        reveal_with_fuel(escape, 8);
        assert(kept@.drop_last().drop_last().drop_last().drop_last().drop_last().drop_last().drop_last() =~= Seq::<u8>::empty());
    }
    // ":", "/" and "@" stay; " " gives "%20", "&" gives "%26", "=" gives "%3D", "?" gives "%3F", "#" gives "%23"
    let colon: [u8; 1] = [58];
    let r = path_escape_bytes(&colon);
    assert(r@ =~= seq![58u8]) by {
        assert(colon@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(colon@) == escape(colon@.drop_last()) + escape_byte(58u8));
    }
    let slash: [u8; 1] = [47];
    let r = path_escape_bytes(&slash);
    assert(r@ =~= seq![47u8]) by {
        assert(slash@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(slash@) == escape(slash@.drop_last()) + escape_byte(47u8));
    }
    let at: [u8; 1] = [64];
    let r = path_escape_bytes(&at);
    assert(r@ =~= seq![64u8]) by {
        assert(at@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(at@) == escape(at@.drop_last()) + escape_byte(64u8));
    }
    let amp: [u8; 1] = [38];
    let r = path_escape_bytes(&amp);
    assert(r@ =~= seq![37u8, 50, 54]) by {
        assert(amp@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(amp@) == escape(amp@.drop_last()) + escape_byte(38u8));
    }
    let eq: [u8; 1] = [61];
    let r = path_escape_bytes(&eq);
    assert(r@ =~= seq![37u8, 51, 68]) by {
        assert(eq@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(eq@) == escape(eq@.drop_last()) + escape_byte(61u8));
    }
    let question: [u8; 1] = [63];
    let r = path_escape_bytes(&question);
    assert(r@ =~= seq![37u8, 51, 70]) by {
        assert(question@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(question@) == escape(question@.drop_last()) + escape_byte(63u8));
    }
    let hash: [u8; 1] = [35];
    let r = path_escape_bytes(&hash);
    assert(r@ =~= seq![37u8, 50, 51]) by {
        assert(hash@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(hash@) == escape(hash@.drop_last()) + escape_byte(35u8));
    }
    let space: [u8; 1] = [32];
    let r = path_escape_bytes(&space);
    assert(r@ =~= seq![37u8, 50, 48]) by {
        assert(space@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(space@) == escape(space@.drop_last()) + escape_byte(32u8));
    }
    // the byte 0xFF gives "%FF", NUL gives "%00"
    let top: [u8; 1] = [255];
    let r = path_escape_bytes(&top);
    assert(r@ =~= seq![37u8, 70, 70]) by {
        assert(top@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(top@) == escape(top@.drop_last()) + escape_byte(255u8));
    }
    let nul: [u8; 1] = [0];
    let r = path_escape_bytes(&nul);
    assert(r@ =~= seq![37u8, 48, 48]) by {
        assert(nul@.drop_last() =~= Seq::<u8>::empty());
        assert(escape(nul@) == escape(nul@.drop_last()) + escape_byte(0u8));
    }
    // "a b" gives "a%20b"
    let ab: [u8; 3] = [97, 32, 98];
    let r = path_escape_bytes(&ab);
    assert(r@ =~= seq![97u8, 37, 50, 48, 98]) by {
        reveal_with_fuel(escape, 4);
        assert(ab@.drop_last().drop_last().drop_last() =~= Seq::<u8>::empty());
        assert(ab@.drop_last().drop_last() =~= seq![97u8]);
        assert(ab@.drop_last() =~= seq![97u8, 32]);
    }
}

}
