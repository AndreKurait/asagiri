use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `tmp/rosetta.`, written out so the contract does not lean on the item it checks.
spec fn prefix() -> Seq<u8> {
    seq![b't', b'm', b'p', b'/', b'r', b'o', b's', b'e', b't', b't', b'a', b'.']
}

spec fn digit(b: u8) -> bool {
    b'0' <= b <= b'9'
}

/// `rel` is `tmp/rosetta.` + A + `.` + B where the dot is at `k` and A and B
/// are nonempty runs of ASCII digits.
spec fn split_at(rel: Seq<u8>, k: int) -> bool {
    &&& 12 < k < rel.len() - 1
    &&& rel[k] == b'.'
    &&& forall|i: int| 12 <= i < rel.len() && i != k ==> #[trigger] digit(rel[i])
}

/// The runtime's file in /tmp: `tmp/rosetta.<pid>.<uid>`.
spec fn tmp_file(rel: Seq<u8>) -> bool {
    rel.len() >= 12 && rel.subrange(0, 12) == prefix() && exists|k: int| split_at(rel, k)
}

fn is_tmp_file(rel: &[u8]) -> (result: bool)
    ensures
        result == tmp_file(rel@),
        result ==> rel@.subrange(0, 12) == prefix(),
        result ==> exists|k: int| #[trigger] split_at(rel@, k),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // tmp/rosetta.12.0
    let a: [u8; 16] = [b't', b'm', b'p', b'/', b'r', b'o', b's', b'e', b't', b't', b'a', b'.', b'1', b'2', b'.', b'0'];
    let yes = is_tmp_file(&a);
    assert(yes) by {
        assert(a@.subrange(0, 12) =~= prefix());
        assert(split_at(a@, 14));
    }
    // tmp/rosetta.4021.1000
    let b: [u8; 21] = [b't', b'm', b'p', b'/', b'r', b'o', b's', b'e', b't', b't', b'a', b'.', b'4', b'0', b'2', b'1', b'.', b'1', b'0', b'0', b'0'];
    let yes = is_tmp_file(&b);
    assert(yes) by {
        assert(b@.subrange(0, 12) =~= prefix());
        assert(split_at(b@, 16));
    }
    // tmp/rosetta.12: no uid
    let c: [u8; 14] = [b't', b'm', b'p', b'/', b'r', b'o', b's', b'e', b't', b't', b'a', b'.', b'1', b'2'];
    let no = is_tmp_file(&c);
    assert(!no) by {
        assert forall|k: int| !split_at(c@, k) by {
            if 12 < k < 13 { assert(c@[k] != b'.'); }
        }
    }
    // tmp/rosetta.a.0: not a number
    let d: [u8; 15] = [b't', b'm', b'p', b'/', b'r', b'o', b's', b'e', b't', b't', b'a', b'.', b'a', b'.', b'0'];
    let no = is_tmp_file(&d);
    assert(!no) by {
        assert forall|k: int| !split_at(d@, k) by {
            if split_at(d@, k) { assert(digit(d@[12])); }
        }
    }
    // tmp/rosetta.1.2.3: a third part
    let e: [u8; 17] = [b't', b'm', b'p', b'/', b'r', b'o', b's', b'e', b't', b't', b'a', b'.', b'1', b'.', b'2', b'.', b'3'];
    let no = is_tmp_file(&e);
    assert(!no) by {
        assert forall|k: int| !split_at(e@, k) by {
            if split_at(e@, k) {
                if k == 13 { assert(digit(e@[15])); } else { assert(digit(e@[13])); }
            }
        }
    }
    // tmp/rosetta..1: empty pid
    let f: [u8; 14] = [b't', b'm', b'p', b'/', b'r', b'o', b's', b'e', b't', b't', b'a', b'.', b'.', b'1'];
    let no = is_tmp_file(&f);
    assert(!no) by {
        assert forall|k: int| !split_at(f@, k) by {
            if split_at(f@, k) { assert(digit(f@[12])); }
        }
    }
    // var/tmp/rosetta.1.2: another directory
    let g: [u8; 20] = [b'v', b'a', b'r', b'/', b't', b'm', b'p', b'/', b'r', b'o', b's', b'e', b't', b't', b'a', b'.', b'1', b'.', b'2', b'x'];
    let no = is_tmp_file(&g);
    assert(!no) by { assert(g@.subrange(0, 12)[0] != prefix()[0]); }
    // tmp/rosetta.1.: empty uid
    let h: [u8; 14] = [b't', b'm', b'p', b'/', b'r', b'o', b's', b'e', b't', b't', b'a', b'.', b'1', b'.'];
    let no = is_tmp_file(&h);
    assert(!no) by {
        assert forall|k: int| !split_at(h@, k) by {
            if split_at(h@, k) { assert(digit(h@[13])); }
        }
    }
}

}
