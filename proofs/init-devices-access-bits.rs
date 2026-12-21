use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn letter(b: u8) -> bool {
    b == b'r' || b == b'w' || b == b'm'
}

// One of the first n bytes is c.
spec fn has(s: Seq<u8>, n: int, c: u8) -> bool {
    exists|i: int| 0 <= i < n && #[trigger] s[i] == c
}

// Nonempty and only r, w and m.
spec fn valid(s: Seq<u8>) -> bool {
    s.len() > 0 && forall|i: int| 0 <= i < s.len() ==> letter(#[trigger] s[i])
}

// MKNOD 1 for an m, READ 2 for an r, WRITE 4 for a w, however often each is given.
spec fn value(s: Seq<u8>) -> int {
    (if has(s, s.len() as int, b'm') { 1int } else { 0int })
        + (if has(s, s.len() as int, b'r') { 2int } else { 0int })
        + (if has(s, s.len() as int, b'w') { 4int } else { 0int })
}

proof fn bits_step(a: u32)
    requires
        a < 8,
    ensures
        (a | 1) < 8 && (a | 1) & 1 != 0 && ((a | 1) & 2) == (a & 2) && ((a | 1) & 4) == (a & 4),
        (a | 2) < 8 && (a | 2) & 2 != 0 && ((a | 2) & 1) == (a & 1) && ((a | 2) & 4) == (a & 4),
        (a | 4) < 8 && (a | 4) & 4 != 0 && ((a | 4) & 1) == (a & 1) && ((a | 4) & 2) == (a & 2),
{
    assert((a | 1) < 8 && (a | 1) & 1 != 0 && ((a | 1) & 2) == (a & 2) && ((a | 1) & 4) == (a & 4)) by (bit_vector)
        requires a < 8;
    assert((a | 2) < 8 && (a | 2) & 2 != 0 && ((a | 2) & 1) == (a & 1) && ((a | 2) & 4) == (a & 4)) by (bit_vector)
        requires a < 8;
    assert((a | 4) < 8 && (a | 4) & 4 != 0 && ((a | 4) & 1) == (a & 1) && ((a | 4) & 2) == (a & 2)) by (bit_vector)
        requires a < 8;
}

proof fn bits_value(a: u32)
    requires
        a < 8,
    ensures
        a == (if a & 1 != 0 { 1u32 } else { 0u32 }) + (if a & 2 != 0 { 2u32 } else { 0u32 }) + (if a & 4 != 0 { 4u32 } else { 0u32 }),
{
    assert(a == (if a & 1 != 0 { 1u32 } else { 0u32 }) + (if a & 2 != 0 { 2u32 } else { 0u32 }) + (if a & 4 != 0 { 4u32 } else { 0u32 })) by (bit_vector)
        requires a < 8;
}

fn access_bits(perms: &str) -> (result: Option<u32>)
    ensures
        result is Some == valid(encode_utf8(perms@)),
        result is Some ==> result->Some_0 == value(encode_utf8(perms@)),
        result is Some ==> 1 <= result->Some_0 <= 7,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("rwm");
        is_ascii_chars_encode_utf8("rwm"@);
        reveal_strlit("r");
        is_ascii_chars_encode_utf8("r"@);
        reveal_strlit("rr");
        is_ascii_chars_encode_utf8("rr"@);
        reveal_strlit("mw");
        is_ascii_chars_encode_utf8("mw"@);
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
        reveal_strlit("rwx");
        is_ascii_chars_encode_utf8("rwx"@);
        reveal_strlit("R");
        is_ascii_chars_encode_utf8("R"@);
        reveal_strlit("r w");
        is_ascii_chars_encode_utf8("r w"@);
    }
    let all = access_bits("rwm");
    proof {
        let s = encode_utf8("rwm"@);
        assert(s[0] == b'r' && s[1] == b'w' && s[2] == b'm');
        assert(has(s, 3, b'r') && has(s, 3, b'w') && has(s, 3, b'm'));
    }
    assert(all == Some(7u32));
    let read = access_bits("r");
    proof {
        let s = encode_utf8("r"@);
        assert(s[0] == b'r');
        assert(has(s, 1, b'r'));
    }
    assert(read == Some(2u32));
    let twice = access_bits("rr");
    proof {
        let s = encode_utf8("rr"@);
        assert(s[0] == b'r' && s[1] == b'r');
        assert(has(s, 2, b'r'));
    }
    assert(twice == Some(2u32));
    let make_write = access_bits("mw");
    proof {
        let s = encode_utf8("mw"@);
        assert(s[0] == b'm' && s[1] == b'w');
        assert(has(s, 2, b'm') && has(s, 2, b'w'));
    }
    assert(make_write == Some(5u32));
    let empty = access_bits("");
    assert(empty == None::<u32>);
    let exec = access_bits("rwx");
    proof {
        let s = encode_utf8("rwx"@);
        assert(!letter(s[2]));
    }
    assert(exec == None::<u32>);
    let upper = access_bits("R");
    proof {
        let s = encode_utf8("R"@);
        assert(!letter(s[0]));
    }
    assert(upper == None::<u32>);
    let space = access_bits("r w");
    proof {
        let s = encode_utf8("r w"@);
        assert(!letter(s[1]));
    }
    assert(space == None::<u32>);
}

}
