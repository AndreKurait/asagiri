use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// m is where the name ends: the first NUL byte, or the end of the input.
spec fn is_name_end(s: Seq<u8>, m: int) -> bool {
    &&& 0 <= m <= s.len()
    &&& (m == s.len() || s[m] == 0)
    &&& forall|i: int| 0 <= i < m ==> s[i] != 0
}

// The name s[..m] is empty, "." or "..".
spec fn dot_name(s: Seq<u8>, m: int) -> bool {
    m == 0 || (m == 1 && s[0] == b'.') || (m == 2 && s[0] == b'.' && s[1] == b'.')
}

spec fn has_slash(s: Seq<u8>, m: int) -> bool {
    exists|i: int| 0 <= i < m && s[i] == b'/'
}

proof fn name_end_unique(s: Seq<u8>, a: int, b: int)
    requires is_name_end(s, a), is_name_end(s, b),
    ensures a == b,
{
    if a < b {
        assert(s[a] != 0);
    } else if b < a {
        assert(s[b] != 0);
    }
}

fn valid_name_len(raw: &[u8]) -> (result: Result<usize, i32>)
    ensures
        match result {
            Ok(len) => is_name_end(raw@, len as int),
            Err(code) => code == 22,
        },
        match result {
            Ok(len) => !dot_name(raw@, len as int) && !has_slash(raw@, len as int),
            Err(_) => true,
        },
        result is Err ==> forall|m: int| is_name_end(raw@, m) ==> dot_name(raw@, m) || has_slash(raw@, m),
{
/* EXECUTABLE_BODY */
}

proof fn rejection_is_for_the_name(s: Seq<u8>, len: int, m: int)
    requires is_name_end(s, len), is_name_end(s, m), dot_name(s, len) || has_slash(s, len),
    ensures dot_name(s, m) || has_slash(s, m),
{
    name_end_unique(s, len, m);
}

fn accepted(raw: &[u8], expected: usize)
    requires
        is_name_end(raw@, expected as int),
        !dot_name(raw@, expected as int),
        !has_slash(raw@, expected as int),
{
    let result = valid_name_len(raw);
    proof {
        if let Ok(len) = result {
            name_end_unique(raw@, len as int, expected as int);
        }
    }
    assert(result == Ok::<usize, i32>(expected));
}

fn main() {
    let plain = [104u8, 101u8, 108u8, 108u8, 111u8, 46u8, 116u8, 120u8, 116u8, 0u8];
    accepted(&plain, 9);
    let no_nul = [97u8];
    accepted(&no_nul, 1);
    let after_nul = [97u8, 0u8, 47u8, 46u8, 46u8];
    accepted(&after_nul, 1);
    let dots3 = [46u8, 46u8, 46u8, 0u8];
    accepted(&dots3, 3);
    let hidden = [46u8, 97u8];
    accepted(&hidden, 2);
    let empty: [u8; 0] = [];
    let r_empty = valid_name_len(&empty);
    assert(r_empty == Err::<usize, i32>(22));
    let leading_nul = [0u8, 97u8, 98u8, 99u8];
    let r_leading_nul = valid_name_len(&leading_nul);
    assert(r_leading_nul == Err::<usize, i32>(22));
    let dot = [46u8, 0u8];
    let r_dot = valid_name_len(&dot);
    assert(r_dot == Err::<usize, i32>(22));
    let dotdot = [46u8, 46u8];
    let r_dotdot = valid_name_len(&dotdot);
    assert(r_dotdot == Err::<usize, i32>(22));
    let slash = [97u8, 47u8, 98u8, 0u8];
    let r_slash = valid_name_len(&slash);
    assert(r_slash == Err::<usize, i32>(22));
    let trailing_slash = [97u8, 98u8, 47u8];
    let r_trailing_slash = valid_name_len(&trailing_slash);
    assert(r_trailing_slash == Err::<usize, i32>(22));
    let root = [47u8];
    let r_root = valid_name_len(&root);
    assert(r_root == Err::<usize, i32>(22));
}

}
