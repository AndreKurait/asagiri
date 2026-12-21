use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The bytes of `hostrelay`.
spec fn word() -> Seq<u8> {
    seq![b'h', b'o', b's', b't', b'r', b'e', b'l', b'a', b'y']
}

// Where the NUL-separated field starting at `from` ends: the first NUL at or
// after `from`, or the end of the input.
spec fn field_end(s: Seq<u8>, from: int) -> int
    decreases s.len() - from,
{
    if from < 0 || from >= s.len() {
        s.len() as int
    } else if s[from] == 0 {
        from
    } else {
        field_end(s, from + 1)
    }
}

// What splitting on NUL gives: a first field (argv[0]) that is non-empty
// and ends at a NUL, and a second field (argv[1]) that is exactly `hostrelay`.
spec fn hostrelay_cmdline(s: Seq<u8>) -> bool {
    let e0 = field_end(s, 0);
    0 < e0 < s.len() && s.subrange(e0 + 1, field_end(s, e0 + 1)) == word()
}

proof fn field_end_bounds(s: Seq<u8>, from: int)
    requires
        0 <= from <= s.len(),
    ensures
        from <= field_end(s, from) <= s.len(),
        field_end(s, from) < s.len() ==> s[field_end(s, from)] == 0,
        forall|q: int| from <= q < field_end(s, from) ==> s[q] != 0,
    decreases s.len() - from,
{
    if from < s.len() && s[from] != 0 {
        field_end_bounds(s, from + 1);
    }
}

fn is_hostrelay_cmdline(cmdline: &[u8]) -> (result: bool)
    ensures
        result == hostrelay_cmdline(cmdline@),
        cmdline@.len() == 0 ==> !result,
        cmdline@.len() > 0 && cmdline@[0] == 0 ==> !result,
        (forall|i: int| 0 <= i < cmdline@.len() ==> #[trigger] cmdline@[i] != 0) ==> !result,
        result ==> exists|e0: int| 0 < e0 && e0 + 10 <= cmdline@.len() && #[trigger] cmdline@[e0] == 0
            && cmdline@.subrange(e0 + 1, e0 + 10) == word()
            && (e0 + 10 == cmdline@.len() || cmdline@[e0 + 10] == 0),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(field_end, 12);
    }
    // /usr/local/bin/asagiri, then hostrelay, then a trailing NUL.
    let full: [u8; 33] = [b'/', b'u', b's', b'r', b'/', b'l', b'o', b'c', b'a', b'l', b'/', b'b', b'i', b'n', b'/',
        b'a', b's', b'a', b'g', b'i', b'r', b'i', 0u8, b'h', b'o', b's', b't', b'r', b'e', b'l', b'a', b'y', 0u8];
    let r = is_hostrelay_cmdline(&full);
    assert(r) by {
        assert(field_end(full@, 0) == 22) by {
            field_end_bounds(full@, 0);
        }
        assert(field_end(full@, 23) == 32);
        assert(full@.subrange(23, 32) =~= word());
    }
    // asagiri, then hostrelay at the very end.
    let bare: [u8; 17] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', 0u8, b'h', b'o', b's', b't', b'r', b'e', b'l', b'a', b'y'];
    let r = is_hostrelay_cmdline(&bare);
    assert(r) by {
        assert(field_end(bare@, 0) == 7);
        assert(field_end(bare@, 8) == 17);
        assert(bare@.subrange(8, 17) =~= word());
    }
    // asagiri daemon.
    let daemon: [u8; 15] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', 0u8, b'd', b'a', b'e', b'm', b'o', b'n', 0u8];
    let r = is_hostrelay_cmdline(&daemon);
    assert(!r) by {
        assert(field_end(daemon@, 0) == 7);
        assert(field_end(daemon@, 8) == 14);
        assert(daemon@.subrange(8, 14).len() == 6);
    }
    // hostrelay only as argv[2]: sh -c hostrelay.
    let third: [u8; 18] = [b's', b'h', 0u8, b'-', b'c', 0u8, b'h', b'o', b's', b't', b'r', b'e', b'l', b'a', b'y', 0u8, b'x', 0u8];
    let r = is_hostrelay_cmdline(&third);
    assert(!r) by {
        assert(field_end(third@, 0) == 2);
        assert(field_end(third@, 3) == 5);
        assert(third@.subrange(3, 5).len() == 2);
    }
    // An empty argv[0] (as a zombie's empty cmdline).
    let zombie: [u8; 11] = [0u8, b'h', b'o', b's', b't', b'r', b'e', b'l', b'a', b'y', 0u8];
    let r = is_hostrelay_cmdline(&zombie);
    assert(!r);
    let empty: [u8; 0] = [];
    let r = is_hostrelay_cmdline(&empty);
    assert(!r);
    // One field only, and hostrelay with one more letter.
    let alone: [u8; 7] = [b'a', b's', b'a', b'g', b'i', b'r', b'i'];
    let r = is_hostrelay_cmdline(&alone);
    assert(!r);
    let longer: [u8; 12] = [b'a', 0u8, b'h', b'o', b's', b't', b'r', b'e', b'l', b'a', b'y', b's'];
    let r = is_hostrelay_cmdline(&longer);
    assert(!r) by {
        assert(field_end(longer@, 0) == 1);
        assert(field_end(longer@, 2) == 12);
        assert(longer@.subrange(2, 12).len() == 10);
    }
    // One letter different.
    let other: [u8; 11] = [b'a', 0u8, b'h', b'o', b's', b't', b'r', b'e', b'l', b'a', b'x'];
    let r = is_hostrelay_cmdline(&other);
    assert(!r) by {
        assert(field_end(other@, 0) == 1);
        assert(field_end(other@, 2) == 11);
        assert(other@.subrange(2, 11)[8] == b'x');
        assert(word()[8] == b'y');
    }
}

}
