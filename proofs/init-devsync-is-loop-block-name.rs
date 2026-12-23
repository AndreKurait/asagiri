use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS:name */
/* EXECUTABLE_ITEMS:uevent */

spec fn digit(b: u8) -> bool {
    b'0' <= b <= b'9'
}

// s[from..to] is one or more ASCII digits.
spec fn digits(s: Seq<u8>, from: int, to: int) -> bool {
    &&& 0 <= from < to <= s.len()
    &&& forall|i: int| from <= i < to ==> digit(#[trigger] s[i])
}

// ^loop[0-9]+(p[0-9]+)?$ over the name's bytes, and at most 32 of them.
spec fn loop_block_name(s: Seq<u8>) -> bool {
    &&& s.len() <= 32
    &&& s.len() >= 4 && s[0] == b'l' && s[1] == b'o' && s[2] == b'o' && s[3] == b'p'
    &&& (digits(s, 4, s.len() as int)
        || exists|k: int| #![trigger s[k]] s[k] == b'p' && digits(s, 4, k) && digits(s, k + 1, s.len() as int))
}

fn is_loop_block_name(bytes: &[u8]) -> (result: bool)
    ensures
        result == loop_block_name(bytes@),
        result ==> 5 <= bytes@.len() <= 32,
        result ==> forall|i: int| 0 <= i < bytes@.len() ==> {
            let b = #[trigger] bytes@[i];
            b != b'/' && b != 0u8 && b != b'.'
        },
{
/* EXECUTABLE_BODY:name */
}

// No NUL in p[a..b].
spec fn no_nul(p: Seq<u8>, a: int, b: int) -> bool {
    forall|i: int| a <= i < b ==> #[trigger] p[i] != 0u8
}

// p[s..e] is one of the fields `<[u8]>::split` on NUL gives: it starts at
// the beginning or just after a NUL, ends at the end or at a NUL, and has
// no NUL inside.
spec fn field_at(p: Seq<u8>, s: int, e: int) -> bool {
    &&& 0 <= s <= e <= p.len()
    &&& (s == 0 || p[s - 1] == 0u8)
    &&& (e == p.len() || p[e] == 0u8)
    &&& no_nul(p, s, e)
}

// The field is exactly `SUBSYSTEM=block`.
spec fn block_field(f: Seq<u8>) -> bool {
    f == SUBSYSTEM_BLOCK@
}

// The field is `DEVNAME=` and then a loop block name.
spec fn loop_field(f: Seq<u8>) -> bool {
    f.len() >= 8 && f.subrange(0, 8) == DEVNAME@ && loop_block_name(f.subrange(8, f.len() as int))
}

// Some field starting before n is a SUBSYSTEM=block field.
spec fn block_before(p: Seq<u8>, n: int) -> bool {
    exists|s: int, e: int| #![trigger field_at(p, s, e)] s < n && field_at(p, s, e) && block_field(p.subrange(s, e))
}

// Some field starting before n is a DEVNAME=<loop name> field.
spec fn loop_before(p: Seq<u8>, n: int) -> bool {
    exists|s: int, e: int| #![trigger field_at(p, s, e)] s < n && field_at(p, s, e) && loop_field(p.subrange(s, e))
}

spec fn has_block(p: Seq<u8>) -> bool {
    exists|s: int, e: int| #![trigger field_at(p, s, e)] field_at(p, s, e) && block_field(p.subrange(s, e))
}

spec fn has_loop(p: Seq<u8>) -> bool {
    exists|s: int, e: int| #![trigger field_at(p, s, e)] field_at(p, s, e) && loop_field(p.subrange(s, e))
}

// Fields do not overlap: one that starts inside another is that one.
proof fn one_field(p: Seq<u8>, start: int, end: int, s: int, e: int)
    requires
        field_at(p, start, end),
        field_at(p, s, e),
        start <= s <= end,
    ensures
        s == start && e == end,
{
    if s > start {
        assert(p[s - 1] != 0u8);
    }
    if e < end {
        assert(p[e] != 0u8);
    }
    if e > end {
        assert(p[end] != 0u8);
    }
}

// Reading the field p[start..end] adds exactly it to the fields seen.
proof fn step(p: Seq<u8>, start: int, end: int)
    requires
        field_at(p, start, end),
    ensures
        block_before(p, end + 1) == (block_before(p, start) || block_field(p.subrange(start, end))),
        loop_before(p, end + 1) == (loop_before(p, start) || loop_field(p.subrange(start, end))),
{
    if block_before(p, end + 1) {
        let (s, e) = choose|s: int, e: int| #![trigger field_at(p, s, e)] s < end + 1 && field_at(p, s, e) && block_field(p.subrange(s, e));
        if s >= start {
            one_field(p, start, end, s, e);
        }
    }
    if block_before(p, start) {
        let (s, e) = choose|s: int, e: int| #![trigger field_at(p, s, e)] s < start && field_at(p, s, e) && block_field(p.subrange(s, e));
        assert(s < end + 1);
    }
    if loop_before(p, end + 1) {
        let (s, e) = choose|s: int, e: int| #![trigger field_at(p, s, e)] s < end + 1 && field_at(p, s, e) && loop_field(p.subrange(s, e));
        if s >= start {
            one_field(p, start, end, s, e);
        }
    }
    if loop_before(p, start) {
        let (s, e) = choose|s: int, e: int| #![trigger field_at(p, s, e)] s < start && field_at(p, s, e) && loop_field(p.subrange(s, e));
        assert(s < end + 1);
    }
}

// Every field starts at or before the end.
proof fn all_fields(p: Seq<u8>)
    ensures
        has_block(p) == block_before(p, p.len() + 1 as int),
        has_loop(p) == loop_before(p, p.len() + 1 as int),
{
    if has_block(p) {
        let (s, e) = choose|s: int, e: int| #![trigger field_at(p, s, e)] field_at(p, s, e) && block_field(p.subrange(s, e));
        assert(s < p.len() + 1);
    }
    if has_loop(p) {
        let (s, e) = choose|s: int, e: int| #![trigger field_at(p, s, e)] field_at(p, s, e) && loop_field(p.subrange(s, e));
        assert(s < p.len() + 1);
    }
}

// `SUBSYSTEM=block` is not a DEVNAME field.
proof fn block_is_not_loop()
    ensures
        !loop_field(SUBSYSTEM_BLOCK@),
{
    assert(SUBSYSTEM_BLOCK@.subrange(0, 8)[0] != DEVNAME@[0]);
}

fn loop_block_uevent(packet: &[u8], loop_name: impl Fn(&[u8]) -> bool) -> (result: bool)
    requires
        forall|d: &[u8]| loop_name.requires((d,)),
        forall|d: &[u8], r: bool| loop_name.ensures((d,), r) ==> r == loop_block_name(d@),
    ensures
        result == (has_block(packet@) && has_loop(packet@)),
{
/* EXECUTABLE_BODY:uevent */
}

// The witnesses get a prover of their own: checked after a rejected body in the same solver,
// they ran out of its resource limit at 30% of the default budget on x86-64 Linux.
#[verifier::spinoff_prover]
fn main() {
    proof {
        reveal_strlit("loop0");
        is_ascii_chars_encode_utf8("loop0"@);
        reveal_strlit("loop1");
        is_ascii_chars_encode_utf8("loop1"@);
        reveal_strlit("loop12");
        is_ascii_chars_encode_utf8("loop12"@);
        reveal_strlit("loop0p1");
        is_ascii_chars_encode_utf8("loop0p1"@);
        reveal_strlit("loop0p2");
        is_ascii_chars_encode_utf8("loop0p2"@);
        reveal_strlit("loop15p12");
        is_ascii_chars_encode_utf8("loop15p12"@);
        reveal_strlit("loop9999999999999999999999999999");
        is_ascii_chars_encode_utf8("loop9999999999999999999999999999"@);
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
        reveal_strlit("loop");
        is_ascii_chars_encode_utf8("loop"@);
        reveal_strlit("loop-control");
        is_ascii_chars_encode_utf8("loop-control"@);
        reveal_strlit("loop0p");
        is_ascii_chars_encode_utf8("loop0p"@);
        reveal_strlit("loopp1");
        is_ascii_chars_encode_utf8("loopp1"@);
        reveal_strlit("loop0p1p2");
        is_ascii_chars_encode_utf8("loop0p1p2"@);
        reveal_strlit("loopx");
        is_ascii_chars_encode_utf8("loopx"@);
        reveal_strlit("loop0px");
        is_ascii_chars_encode_utf8("loop0px"@);
        reveal_strlit("sda");
        is_ascii_chars_encode_utf8("sda"@);
        reveal_strlit("sda1");
        is_ascii_chars_encode_utf8("sda1"@);
        reveal_strlit("vda");
        is_ascii_chars_encode_utf8("vda"@);
        reveal_strlit("dm-0");
        is_ascii_chars_encode_utf8("dm-0"@);
        reveal_strlit("../loop0");
        is_ascii_chars_encode_utf8("../loop0"@);
        reveal_strlit("loop0/p1");
        is_ascii_chars_encode_utf8("loop0/p1"@);
        reveal_strlit("loop9999999999999999999999999999999999999999");
        is_ascii_chars_encode_utf8("loop9999999999999999999999999999999999999999"@);
        reveal_strlit("loop99999999999999999999999999999");
        is_ascii_chars_encode_utf8("loop99999999999999999999999999999"@);
        reveal_strlit("loop0\0");
        is_ascii_chars_encode_utf8("loop0\0"@);
    }
    let ok0 = is_loop_block_name("loop0".as_bytes());
    assert(ok0);
    let ok1 = is_loop_block_name("loop1".as_bytes());
    assert(ok1);
    let ok2 = is_loop_block_name("loop12".as_bytes());
    assert(ok2);
    let ok3 = is_loop_block_name("loop0p1".as_bytes());
    assert(ok3);
    let ok4 = is_loop_block_name("loop0p2".as_bytes());
    assert(ok4);
    let ok5 = is_loop_block_name("loop15p12".as_bytes());
    assert(ok5);
    let ok6 = is_loop_block_name("loop9999999999999999999999999999".as_bytes());
    assert(ok6);
    let bad0 = is_loop_block_name("".as_bytes());
    assert(!bad0);
    let bad1 = is_loop_block_name("loop".as_bytes());
    assert(!bad1);
    let bad2 = is_loop_block_name("loop-control".as_bytes());
    proof {
        assert(!digit(encode_utf8("loop-control"@)[4]));
    }
    assert(!bad2);
    let bad3 = is_loop_block_name("loop0p".as_bytes());
    proof {
        let s = encode_utf8("loop0p"@);
        assert(s[4] == b'0' && s[5] == b'p');
    }
    assert(!bad3);
    let bad4 = is_loop_block_name("loopp1".as_bytes());
    proof {
        let s = encode_utf8("loopp1"@);
        assert(s[4] == b'p' && s[5] == b'1');
    }
    assert(!bad4);
    let bad5 = is_loop_block_name("loop0p1p2".as_bytes());
    proof {
        let s = encode_utf8("loop0p1p2"@);
        assert(s[4] == b'0' && s[5] == b'p' && s[6] == b'1' && s[7] == b'p' && s[8] == b'2');
    }
    assert(!bad5);
    let bad6 = is_loop_block_name("loopx".as_bytes());
    proof {
        let s = encode_utf8("loopx"@);
        assert(s[4] == b'x');
    }
    assert(!bad6);
    let bad7 = is_loop_block_name("loop0px".as_bytes());
    proof {
        let s = encode_utf8("loop0px"@);
        assert(s[4] == b'0' && s[5] == b'p' && s[6] == b'x');
    }
    assert(!bad7);
    let bad8 = is_loop_block_name("sda".as_bytes());
    assert(!bad8);
    let bad9 = is_loop_block_name("sda1".as_bytes());
    assert(!bad9);
    let bad10 = is_loop_block_name("vda".as_bytes());
    assert(!bad10);
    let bad11 = is_loop_block_name("dm-0".as_bytes());
    assert(!bad11);
    let bad12 = is_loop_block_name("../loop0".as_bytes());
    assert(!bad12);
    let bad13 = is_loop_block_name("loop0/p1".as_bytes());
    proof {
        let s = encode_utf8("loop0/p1"@);
        assert(s[4] == b'0' && s[5] == b'/' && s[6] == b'p' && s[7] == b'1');
    }
    assert(!bad13);
    let bad14 = is_loop_block_name("loop9999999999999999999999999999999999999999".as_bytes());
    assert(!bad14);
    let bad15 = is_loop_block_name("loop99999999999999999999999999999".as_bytes());
    assert(!bad15);
    let bad16 = is_loop_block_name("loop0\0".as_bytes());
    proof {
        let s = encode_utf8("loop0\0"@);
        assert(s[4] == b'0' && s[5] == 0u8);
    }
    assert(!bad16);

    uevent_witnesses();
    proof {
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
    }
    let empty = "".as_bytes();
    proof {
        assert forall|s: int, e: int| field_at(empty@, s, e) implies !block_field(empty@.subrange(s, e)) && !loop_field(empty@.subrange(s, e)) by {
            assert(empty@.subrange(s, e).len() == 0);
        }
    }
    let r = loop_block_uevent(empty, is_loop_block_name);
    assert(!r);
}

fn uevent_witnesses() {
    // uevent datagrams: the kernel's loop partition add event, the same for
    // dm-0, a net device named loop0, and short edge cases.
    proof {
        reveal_strlit("add@/devices/virtual/block/loop0/loop0p1\0ACTION=add\0SUBSYSTEM=block\0DEVNAME=loop0p1\0");
        is_ascii_chars_encode_utf8("add@/devices/virtual/block/loop0/loop0p1\0ACTION=add\0SUBSYSTEM=block\0DEVNAME=loop0p1\0"@);
        reveal_strlit("SUBSYSTEM=block\0DEVNAME=dm-0");
        is_ascii_chars_encode_utf8("SUBSYSTEM=block\0DEVNAME=dm-0"@);
        reveal_strlit("SUBSYSTEM=net\0DEVNAME=loop0");
        is_ascii_chars_encode_utf8("SUBSYSTEM=net\0DEVNAME=loop0"@);
        reveal_strlit("DEVNAME=loop0\0SUBSYSTEM=block");
        is_ascii_chars_encode_utf8("DEVNAME=loop0\0SUBSYSTEM=block"@);
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
    }
    let ev = "add@/devices/virtual/block/loop0/loop0p1\0ACTION=add\0SUBSYSTEM=block\0DEVNAME=loop0p1\0".as_bytes();
    proof {
        assert(field_at(ev@, 52, 67));
        assert(ev@.subrange(52, 67) =~= SUBSYSTEM_BLOCK@);
        assert(field_at(ev@, 68, 83));
        assert(ev@.subrange(68, 83).subrange(0, 8) =~= DEVNAME@);
        let name = ev@.subrange(68, 83).subrange(8, 15);
        assert(name[4] == b'0' && name[5] == b'p' && name[6] == b'1');
        assert(digits(name, 4, 5) && digits(name, 6, 7));
        assert(loop_block_name(name));
    }
    let r = loop_block_uevent(ev, is_loop_block_name);
    assert(r);
    let swapped = "DEVNAME=loop0\0SUBSYSTEM=block".as_bytes();
    proof {
        assert(field_at(swapped@, 14, 29));
        assert(swapped@.subrange(14, 29) =~= SUBSYSTEM_BLOCK@);
        assert(field_at(swapped@, 0, 13));
        assert(swapped@.subrange(0, 13).subrange(0, 8) =~= DEVNAME@);
        let name = swapped@.subrange(0, 13).subrange(8, 13);
        assert(digits(name, 4, 5));
    }
    let r = loop_block_uevent(swapped, is_loop_block_name);
    assert(r);
    let dm = "SUBSYSTEM=block\0DEVNAME=dm-0".as_bytes();
    proof {
        assert(field_at(dm@, 0, 15));
        assert(field_at(dm@, 16, 28));
        assert forall|s: int, e: int| field_at(dm@, s, e) implies !loop_field(dm@.subrange(s, e)) by {
            if s <= 15 {
                one_field(dm@, 0, 15, s, e);
                assert(dm@.subrange(s, e)[0] == b'S');
            } else {
                one_field(dm@, 16, 28, s, e);
                assert(dm@.subrange(s, e).subrange(8, 12)[0] == b'd');
            }
        }
    }
    let r = loop_block_uevent(dm, is_loop_block_name);
    assert(!r);
    let net = "SUBSYSTEM=net\0DEVNAME=loop0".as_bytes();
    proof {
        assert(field_at(net@, 0, 13));
        assert(field_at(net@, 14, 27));
        assert forall|s: int, e: int| field_at(net@, s, e) implies !block_field(net@.subrange(s, e)) by {
            if s <= 13 {
                one_field(net@, 0, 13, s, e);
            } else {
                one_field(net@, 14, 27, s, e);
            }
        }
    }
    let r = loop_block_uevent(net, is_loop_block_name);
    assert(!r);
}


}
