use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `asagiri` in bytes.
spec fn user() -> Seq<u8> {
    seq![97u8, 115, 97, 103, 105, 114, 105]
}

/// The first `:` of the credentials is at `sep`.
spec fn first_colon(d: Seq<u8>, sep: int) -> bool {
    0 <= sep < d.len() && d[sep] == 58u8 && forall|i: int| 0 <= i < sep ==> #[trigger] d[i] != 58u8
}

/// The credentials name the user `asagiri` (everything before the first `:`)
/// and carry a password of at most PASSWORD_MAX bytes after it.
spec fn accepted(d: Seq<u8>) -> bool {
    exists|sep: int| #[trigger] first_colon(d, sep) && d.subrange(0, sep) == user() && d.len() - sep - 1 <= PASSWORD_MAX
}

fn password_start(decoded: &[u8]) -> (result: Option<usize>)
    ensures
        result.is_some() == accepted(decoded@),
        result matches Some(start) ==> start == 8 && first_colon(decoded@, 7),
        result matches Some(start) ==> decoded@.len() - start <= PASSWORD_MAX,
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert(PASSWORD_MAX == 256);
    // "asagiri:" and an empty password
    let bare: [u8; 8] = [97, 115, 97, 103, 105, 114, 105, 58];
    let r = password_start(&bare);
    assert(r == Some(8usize)) by {
        assert(first_colon(bare@, 7));
        assert(bare@.subrange(0, 7) =~= user());
    }
    // "asagiri:a:b": the password may hold a colon
    let colon: [u8; 11] = [97, 115, 97, 103, 105, 114, 105, 58, 97, 58, 98];
    let r = password_start(&colon);
    assert(r == Some(8usize)) by {
        assert(first_colon(colon@, 7));
        assert(colon@.subrange(0, 7) =~= user());
    }
    // "other:pw"
    let other: [u8; 8] = [111, 116, 104, 101, 114, 58, 112, 119];
    let r = password_start(&other);
    assert(r.is_none());
    // "asagiri" with no colon, "Asagiri:pw", "asagiri" + 256 + 1 password bytes
    let short: [u8; 7] = [97, 115, 97, 103, 105, 114, 105];
    let r = password_start(&short);
    assert(r.is_none());
    let upper: [u8; 10] = [65, 115, 97, 103, 105, 114, 105, 58, 112, 119];
    let r = password_start(&upper);
    assert(r.is_none());
    let mut long: Vec<u8> = Vec::new();
    long.push(97); long.push(115); long.push(97); long.push(103);
    long.push(105); long.push(114); long.push(105); long.push(58);
    let mut n = 0usize;
    while n < 256
        invariant
            0 <= n <= 256,
            long@.len() == 8 + n,
            long@[0] == 97u8, long@[1] == 115u8, long@[2] == 97u8, long@[3] == 103u8,
            long@[4] == 105u8, long@[5] == 114u8, long@[6] == 105u8, long@[7] == 58u8,
        decreases 256 - n,
    {
        long.push(120);
        n += 1;
    }
    let r = password_start(long.as_slice());
    assert(r == Some(8usize)) by {
        assert(first_colon(long@, 7));
        assert(long@.subrange(0, 7) =~= user());
    }
    long.push(120);
    let r = password_start(long.as_slice());
    assert(r.is_none());
}

}
