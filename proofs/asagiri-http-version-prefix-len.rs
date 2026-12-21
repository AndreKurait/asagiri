use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn digit_or_dot(c: u8) -> bool {
    (b'0' <= c <= b'9') || c == b'.'
}

// `k` is where the rest of `b` starts after an API version prefix: `b` begins
// with `/v`, bytes 2..k are one or more digits and dots, and byte k is `/`.
spec fn cut_at(b: Seq<u8>, k: int) -> bool {
    b.len() >= 2 && b[0] == b'/' && b[1] == b'v' && 2 < k < b.len() && b[k] == b'/'
        && forall|m: int| 2 <= m < k ==> digit_or_dot(#[trigger] b[m])
}

fn version_prefix_len(b: &[u8]) -> (result: usize)
    ensures
        forall|k: int| #[trigger] cut_at(b@, k) ==> result == k,
        result != 0 ==> cut_at(b@, result as int),
        result <= b@.len(),
        result != 0 ==> b@[result as int] == b'/',
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = version_prefix_len(&empty);
    assert(r == 0);
    let versioned: [u8; 11] = [b'/', b'v', b'1', b'.', b'4', b'7', b'/', b'i', b'n', b'f', b'o'];
    let r = version_prefix_len(&versioned);
    proof {
        assert(versioned@[0] == b'/');
        assert(versioned@[1] == b'v');
        assert(versioned@[2] == b'1');
        assert(versioned@[3] == b'.');
        assert(versioned@[4] == b'4');
        assert(versioned@[5] == b'7');
        assert(versioned@[6] == b'/');
        assert(cut_at(versioned@, 6));
    }
    assert(r == 6);
    let plain: [u8; 5] = [b'/', b'i', b'n', b'f', b'o'];
    let r = version_prefix_len(&plain);
    proof {
        assert(plain@[2] == b'n');
    }
    assert(r == 0);
    let bare_v: [u8; 7] = [b'/', b'v', b'/', b'i', b'n', b'f', b'o'];
    let r = version_prefix_len(&bare_v);
    proof {
        assert(bare_v@[2] == b'/');
    }
    assert(r == 0);
    let no_slash: [u8; 6] = [b'/', b'v', b'1', b'.', b'4', b'7'];
    let r = version_prefix_len(&no_slash);
    proof {
        assert(no_slash@[2] == b'1');
    }
    assert(r == 0);
    let dot: [u8; 8] = [b'/', b'v', b'.', b'/', b'i', b'n', b'f', b'o'];
    let r = version_prefix_len(&dot);
    proof {
        assert(dot@[0] == b'/');
        assert(dot@[1] == b'v');
        assert(dot@[2] == b'.');
        assert(dot@[3] == b'/');
        assert(cut_at(dot@, 3));
    }
    assert(r == 3);
    let upper: [u8; 5] = [b'/', b'V', b'1', b'/', b'x'];
    let r = version_prefix_len(&upper);
    proof {
        assert(upper@[2] == b'1');
    }
    assert(r == 0);
    let letter: [u8; 10] = [b'/', b'v', b'1', b'.', b'x', b'/', b'i', b'n', b'f', b'o'];
    let r = version_prefix_len(&letter);
    proof {
        assert(letter@[2] == b'1');
    }
    assert(r == 0);
    let short: [u8; 2] = [b'/', b'v'];
    let r = version_prefix_len(&short);
    proof {
    }
    assert(r == 0);
    let one: [u8; 4] = [b'/', b'v', b'1', b'/'];
    let r = version_prefix_len(&one);
    proof {
        assert(one@[0] == b'/');
        assert(one@[1] == b'v');
        assert(one@[2] == b'1');
        assert(one@[3] == b'/');
        assert(cut_at(one@, 3));
    }
    assert(r == 3);
}

}
