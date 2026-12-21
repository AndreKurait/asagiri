use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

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

fn is_loop_block_name(name: &str) -> (result: bool)
    ensures
        result == loop_block_name(encode_utf8(name@)),
        result ==> 5 <= encode_utf8(name@).len() <= 32,
        result ==> forall|i: int| 0 <= i < encode_utf8(name@).len() ==> {
            let b = #[trigger] encode_utf8(name@)[i];
            b != b'/' && b != 0u8 && b != b'.'
        },
{
/* EXECUTABLE_BODY */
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
    let ok0 = is_loop_block_name("loop0");
    assert(ok0);
    let ok1 = is_loop_block_name("loop1");
    assert(ok1);
    let ok2 = is_loop_block_name("loop12");
    assert(ok2);
    let ok3 = is_loop_block_name("loop0p1");
    assert(ok3);
    let ok4 = is_loop_block_name("loop0p2");
    assert(ok4);
    let ok5 = is_loop_block_name("loop15p12");
    assert(ok5);
    let ok6 = is_loop_block_name("loop9999999999999999999999999999");
    assert(ok6);
    let bad0 = is_loop_block_name("");
    assert(!bad0);
    let bad1 = is_loop_block_name("loop");
    assert(!bad1);
    let bad2 = is_loop_block_name("loop-control");
    proof {
        assert(!digit(encode_utf8("loop-control"@)[4]));
    }
    assert(!bad2);
    let bad3 = is_loop_block_name("loop0p");
    proof {
        let s = encode_utf8("loop0p"@);
        assert(s[4] == b'0' && s[5] == b'p');
    }
    assert(!bad3);
    let bad4 = is_loop_block_name("loopp1");
    proof {
        let s = encode_utf8("loopp1"@);
        assert(s[4] == b'p' && s[5] == b'1');
    }
    assert(!bad4);
    let bad5 = is_loop_block_name("loop0p1p2");
    proof {
        let s = encode_utf8("loop0p1p2"@);
        assert(s[4] == b'0' && s[5] == b'p' && s[6] == b'1' && s[7] == b'p' && s[8] == b'2');
    }
    assert(!bad5);
    let bad6 = is_loop_block_name("loopx");
    proof {
        let s = encode_utf8("loopx"@);
        assert(s[4] == b'x');
    }
    assert(!bad6);
    let bad7 = is_loop_block_name("loop0px");
    proof {
        let s = encode_utf8("loop0px"@);
        assert(s[4] == b'0' && s[5] == b'p' && s[6] == b'x');
    }
    assert(!bad7);
    let bad8 = is_loop_block_name("sda");
    assert(!bad8);
    let bad9 = is_loop_block_name("sda1");
    assert(!bad9);
    let bad10 = is_loop_block_name("vda");
    assert(!bad10);
    let bad11 = is_loop_block_name("dm-0");
    assert(!bad11);
    let bad12 = is_loop_block_name("../loop0");
    assert(!bad12);
    let bad13 = is_loop_block_name("loop0/p1");
    proof {
        let s = encode_utf8("loop0/p1"@);
        assert(s[4] == b'0' && s[5] == b'/' && s[6] == b'p' && s[7] == b'1');
    }
    assert(!bad13);
    let bad14 = is_loop_block_name("loop9999999999999999999999999999999999999999");
    assert(!bad14);
    let bad15 = is_loop_block_name("loop99999999999999999999999999999");
    assert(!bad15);
    let bad16 = is_loop_block_name("loop0\0");
    proof {
        let s = encode_utf8("loop0\0"@);
        assert(s[4] == b'0' && s[5] == 0u8);
    }
    assert(!bad16);
}

}
