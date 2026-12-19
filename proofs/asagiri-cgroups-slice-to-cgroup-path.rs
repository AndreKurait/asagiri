use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn suffix_bytes() -> Seq<u8> {
    seq![b'.', b's', b'l', b'i', b'c', b'e']
}

// The name ends with ".slice".
spec fn has_suffix(s: Seq<u8>) -> bool {
    s.len() >= 6 && s.subrange(s.len() - 6, s.len() as int) == suffix_bytes()
}

// The name without its ".slice" suffix.
spec fn stem_of(s: Seq<u8>) -> Seq<u8> {
    s.subrange(0, s.len() - 6)
}

spec fn pair_at(stem: Seq<u8>, i: int, c: u8) -> bool {
    stem[i - 1] == c && stem[i] == c
}

// `stem` contains `cc` somewhere.
spec fn has_pair(stem: Seq<u8>, c: u8) -> bool {
    exists|i: int| 1 <= i < stem.len() && #[trigger] pair_at(stem, i, c)
}

// Nonempty, no leading or trailing '-', no "--".
spec fn shape_ok(stem: Seq<u8>) -> bool {
    &&& stem.len() > 0
    &&& stem[0] != b'-'
    &&& stem[stem.len() - 1] != b'-'
    &&& !has_pair(stem, b'-')
}

spec fn allowed(b: u8) -> bool {
    (b'a' <= b && b <= b'z') || (b'A' <= b && b <= b'Z') || (b'0' <= b && b <= b'9')
        || b == b'-' || b == b'_' || b == b'.' || b == b':' || b == b'\\'
}

spec fn chars_ok(stem: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < stem.len() ==> #[trigger] allowed(stem[i])
}

// The first '-'-separated part of `stem` is exactly `word` (a word without '-').
spec fn root_is(stem: Seq<u8>, word: Seq<u8>) -> bool {
    stem == word || (stem.len() > word.len() && stem.subrange(0, word.len() as int) == word
        && stem[word.len() as int] == b'-')
}

spec fn reserved(stem: Seq<u8>) -> bool {
    root_is(stem, seq![b's', b'y', b's', b't', b'e', b'm'])
        || root_is(stem, seq![b'u', b's', b'e', b'r'])
        || root_is(stem, seq![b'i', b'n', b'i', b't'])
}

// The name is accepted.
spec fn valid(s: Seq<u8>) -> bool {
    &&& has_suffix(s)
    &&& shape_ok(stem_of(s))
    &&& chars_ok(stem_of(s))
    &&& !has_pair(stem_of(s), b'.')
    &&& !reserved(stem_of(s))
}

// The path component "/<stem[..j]>.slice".
spec fn component(stem: Seq<u8>, j: int) -> Seq<u8> {
    seq![b'/'] + stem.subrange(0, j) + suffix_bytes()
}

// The components for every cut point j < n, where a cut point is a '-' of the
// stem or its end: for a-b-c, /a.slice then /a-b.slice then /a-b-c.slice.
spec fn expand(stem: Seq<u8>, n: int) -> Seq<u8>
    decreases n,
{
    if n <= 0 || n > stem.len() + 1 {
        seq![]
    } else if n - 1 == stem.len() || stem[n - 1] == b'-' {
        expand(stem, n - 1) + component(stem, n - 1)
    } else {
        expand(stem, n - 1)
    }
}

spec fn cgroup_path(stem: Seq<u8>) -> Seq<u8> {
    expand(stem, stem.len() as int + 1)
}

proof fn expand_starts_with_slash(stem: Seq<u8>, n: int)
    requires 0 <= n <= stem.len() + 1,
    ensures expand(stem, n).len() == 0 || expand(stem, n)[0] == b'/',
    decreases n,
{
    if n > 0 {
        expand_starts_with_slash(stem, n - 1);
    }
}

proof fn path_shape(stem: Seq<u8>)
    ensures
        cgroup_path(stem).len() > 0,
        cgroup_path(stem)[0] == b'/',
        cgroup_path(stem).len() >= stem.len() + 7,
        cgroup_path(stem).subrange(cgroup_path(stem).len() - stem.len() - 7, cgroup_path(stem).len() as int)
            == component(stem, stem.len() as int),
{
    let n = stem.len() + 1;
    expand_starts_with_slash(stem, n - 1);
    assert(cgroup_path(stem) == expand(stem, n - 1) + component(stem, n - 1));
    assert(component(stem, n - 1).len() == stem.len() + 7);
    assert(cgroup_path(stem).subrange(cgroup_path(stem).len() - stem.len() - 7, cgroup_path(stem).len() as int)
        =~= component(stem, stem.len() as int));
}

// With `root_len` the index of the first '-' (or the stem length), the first
// part is `word` exactly when it has that length and those bytes.
proof fn root_matches(stem: Seq<u8>, root_len: int, word: Seq<u8>)
    requires
        0 <= root_len <= stem.len(),
        forall|k: int| 0 <= k < root_len ==> stem[k] != b'-',
        root_len == stem.len() || stem[root_len] == b'-',
        forall|k: int| 0 <= k < word.len() ==> word[k] != b'-',
    ensures
        root_is(stem, word) == (root_len == word.len() && stem.subrange(0, root_len) =~= word),
{
    if root_len == word.len() && stem.subrange(0, root_len) =~= word {
        if root_len == stem.len() {
            assert(stem =~= word);
        }
    }
    if stem == word {
        if root_len < stem.len() {
            assert(word[root_len] == b'-');
        }
        assert(stem.subrange(0, root_len) =~= word);
    } else if root_is(stem, word) {
        if root_len < word.len() {
            assert(stem.subrange(0, word.len() as int)[root_len] == stem[root_len]);
            assert(word[root_len] == b'-');
        }
        assert(root_len == word.len());
    }
}

fn slice_cgroup_path(slice: &[u8]) -> (result: Result<Vec<u8>, SliceError>)
    ensures
        !has_suffix(slice@) ==> result == Err::<Vec<u8>, SliceError>(SliceError::MissingSuffix),
        has_suffix(slice@) && !shape_ok(stem_of(slice@))
            ==> result == Err::<Vec<u8>, SliceError>(SliceError::Invalid),
        has_suffix(slice@) && shape_ok(stem_of(slice@)) && !chars_ok(stem_of(slice@))
            ==> result == Err::<Vec<u8>, SliceError>(SliceError::InvalidCharacters),
        has_suffix(slice@) && shape_ok(stem_of(slice@)) && chars_ok(stem_of(slice@))
            && has_pair(stem_of(slice@), b'.')
            ==> result == Err::<Vec<u8>, SliceError>(SliceError::Invalid),
        has_suffix(slice@) && shape_ok(stem_of(slice@)) && chars_ok(stem_of(slice@))
            && !has_pair(stem_of(slice@), b'.') && reserved(stem_of(slice@))
            ==> result == Err::<Vec<u8>, SliceError>(SliceError::Reserved),
        result.is_ok() == valid(slice@),
        match result {
            Ok(path) => path@ == cgroup_path(stem_of(slice@)),
            Err(_) => true,
        },
        match result {
            Ok(path) => path@.len() > 0 && path@[0] == b'/'
                && path@.len() >= slice@.len() + 1
                && path@.subrange(path@.len() - slice@.len() - 1, path@.len() as int) == seq![b'/'] + slice@,
            Err(_) => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "a.slice"
    let one: [u8; 7] = [b'a', b'.', b's', b'l', b'i', b'c', b'e'];
    proof {
        assert(one@.subrange(1, 7) =~= suffix_bytes());
        assert(stem_of(one@) =~= seq![b'a']);
        reveal_with_fuel(expand, 3);
        assert(cgroup_path(seq![b'a']) =~= seq![b'/', b'a', b'.', b's', b'l', b'i', b'c', b'e']);
        assert(!root_is(seq![b'a'], seq![b'u', b's', b'e', b'r']));
        assert(!root_is(seq![b'a'], seq![b'i', b'n', b'i', b't']));
        assert(!root_is(seq![b'a'], seq![b's', b'y', b's', b't', b'e', b'm']));
        assert(allowed(stem_of(one@)[0]));
    }
    let r = slice_cgroup_path(&one);
    assert(r matches Ok(p) && p@ =~= seq![b'/', b'a', b'.', b's', b'l', b'i', b'c', b'e']);

    // "a-b.slice" -> "/a.slice/a-b.slice"
    let two: [u8; 9] = [b'a', b'-', b'b', b'.', b's', b'l', b'i', b'c', b'e'];
    proof {
        let stem = seq![b'a', b'-', b'b'];
        assert(two@.subrange(3, 9) =~= suffix_bytes());
        assert(stem_of(two@) =~= stem);
        assert(!has_pair(stem, b'-')) by {
            assert forall|i: int| 1 <= i < 3 implies !#[trigger] pair_at(stem, i, b'-') by {}
        }
        assert(!has_pair(stem, b'.')) by {
            assert forall|i: int| 1 <= i < 3 implies !#[trigger] pair_at(stem, i, b'.') by {}
        }
        assert(allowed(stem[0]) && allowed(stem[1]) && allowed(stem[2]));
        reveal_with_fuel(expand, 5);
        assert(stem.subrange(0, 1) =~= seq![b'a']);
        assert(stem.subrange(0, 3) =~= stem);
        assert(cgroup_path(stem) =~= seq![b'/', b'a', b'.', b's', b'l', b'i', b'c', b'e',
            b'/', b'a', b'-', b'b', b'.', b's', b'l', b'i', b'c', b'e']);
    }
    let r = slice_cgroup_path(&two);
    assert(r matches Ok(p) && p@ =~= seq![b'/', b'a', b'.', b's', b'l', b'i', b'c', b'e',
        b'/', b'a', b'-', b'b', b'.', b's', b'l', b'i', b'c', b'e']);

    // ".slice": the empty stem.
    let bare: [u8; 6] = [b'.', b's', b'l', b'i', b'c', b'e'];
    proof {
        assert(bare@.subrange(0, 6) =~= suffix_bytes());
    }
    let r = slice_cgroup_path(&bare);
    assert(r == Err::<Vec<u8>, SliceError>(SliceError::Invalid));

    // "slice" and the empty name: no suffix.
    let short: [u8; 5] = [b's', b'l', b'i', b'c', b'e'];
    let r = slice_cgroup_path(&short);
    assert(r == Err::<Vec<u8>, SliceError>(SliceError::MissingSuffix));
    let empty: [u8; 0] = [];
    let r = slice_cgroup_path(&empty);
    assert(r == Err::<Vec<u8>, SliceError>(SliceError::MissingSuffix));
    // "ab.slicf"
    let wrong: [u8; 8] = [b'a', b'b', b'.', b's', b'l', b'i', b'c', b'f'];
    proof {
        assert(wrong@.subrange(2, 8)[5] == b'f');
    }
    let r = slice_cgroup_path(&wrong);
    assert(r == Err::<Vec<u8>, SliceError>(SliceError::MissingSuffix));

    // "a--b.slice"
    let dashes: [u8; 10] = [b'a', b'-', b'-', b'b', b'.', b's', b'l', b'i', b'c', b'e'];
    proof {
        assert(dashes@.subrange(4, 10) =~= suffix_bytes());
        assert(pair_at(stem_of(dashes@), 2, b'-'));
    }
    let r = slice_cgroup_path(&dashes);
    assert(r == Err::<Vec<u8>, SliceError>(SliceError::Invalid));

    // "a-.slice"
    let trailing: [u8; 8] = [b'a', b'-', b'.', b's', b'l', b'i', b'c', b'e'];
    proof {
        assert(trailing@.subrange(2, 8) =~= suffix_bytes());
    }
    let r = slice_cgroup_path(&trailing);
    assert(r == Err::<Vec<u8>, SliceError>(SliceError::Invalid));

    // "a..b.slice"
    let dots: [u8; 10] = [b'a', b'.', b'.', b'b', b'.', b's', b'l', b'i', b'c', b'e'];
    proof {
        let stem = seq![b'a', b'.', b'.', b'b'];
        assert(dots@.subrange(4, 10) =~= suffix_bytes());
        assert(stem_of(dots@) =~= stem);
        assert(!has_pair(stem, b'-')) by {
            assert forall|i: int| 1 <= i < 4 implies !#[trigger] pair_at(stem, i, b'-') by {}
        }
        assert(allowed(stem[0]) && allowed(stem[1]) && allowed(stem[2]) && allowed(stem[3]));
        assert(pair_at(stem, 2, b'.'));
    }
    let r = slice_cgroup_path(&dots);
    assert(r == Err::<Vec<u8>, SliceError>(SliceError::Invalid));

    // "a/b.slice"
    let slash: [u8; 9] = [b'a', b'/', b'b', b'.', b's', b'l', b'i', b'c', b'e'];
    proof {
        let stem = seq![b'a', b'/', b'b'];
        assert(slash@.subrange(3, 9) =~= suffix_bytes());
        assert(stem_of(slash@) =~= stem);
        assert(!has_pair(stem, b'-')) by {
            assert forall|i: int| 1 <= i < 3 implies !#[trigger] pair_at(stem, i, b'-') by {}
        }
        assert(!allowed(stem[1]));
    }
    let r = slice_cgroup_path(&slash);
    assert(r == Err::<Vec<u8>, SliceError>(SliceError::InvalidCharacters));

    // "user-1.slice" is reserved, "users.slice" is not.
    let user: [u8; 12] = [b'u', b's', b'e', b'r', b'-', b'1', b'.', b's', b'l', b'i', b'c', b'e'];
    proof {
        let stem = seq![b'u', b's', b'e', b'r', b'-', b'1'];
        assert(user@.subrange(6, 12) =~= suffix_bytes());
        assert(stem_of(user@) =~= stem);
        assert(!has_pair(stem, b'-')) by {
            assert forall|i: int| 1 <= i < 6 implies !#[trigger] pair_at(stem, i, b'-') by {}
        }
        assert(!has_pair(stem, b'.')) by {
            assert forall|i: int| 1 <= i < 6 implies !#[trigger] pair_at(stem, i, b'.') by {}
        }
        assert(allowed(stem[0]) && allowed(stem[1]) && allowed(stem[2]) && allowed(stem[3])
            && allowed(stem[4]) && allowed(stem[5]));
        assert(stem.subrange(0, 4) =~= seq![b'u', b's', b'e', b'r']);
    }
    let r = slice_cgroup_path(&user);
    assert(r == Err::<Vec<u8>, SliceError>(SliceError::Reserved));

    let users: [u8; 11] = [b'u', b's', b'e', b'r', b's', b'.', b's', b'l', b'i', b'c', b'e'];
    proof {
        let stem = seq![b'u', b's', b'e', b'r', b's'];
        assert(users@.subrange(5, 11) =~= suffix_bytes());
        assert(stem_of(users@) =~= stem);
        assert(!has_pair(stem, b'-')) by {
            assert forall|i: int| 1 <= i < 5 implies !#[trigger] pair_at(stem, i, b'-') by {}
        }
        assert(!has_pair(stem, b'.')) by {
            assert forall|i: int| 1 <= i < 5 implies !#[trigger] pair_at(stem, i, b'.') by {}
        }
        assert(allowed(stem[0]) && allowed(stem[1]) && allowed(stem[2]) && allowed(stem[3])
            && allowed(stem[4]));
        assert(stem != seq![b'u', b's', b'e', b'r']);
        assert(stem != seq![b'i', b'n', b'i', b't']);
        assert(stem != seq![b's', b'y', b's', b't', b'e', b'm']);
        assert(stem[0] != b'i');
    }
    let r = slice_cgroup_path(&users);
    assert(r.is_ok());

    // "system.slice"
    let system: [u8; 12] = [b's', b'y', b's', b't', b'e', b'm', b'.', b's', b'l', b'i', b'c', b'e'];
    proof {
        let stem = seq![b's', b'y', b's', b't', b'e', b'm'];
        assert(system@.subrange(6, 12) =~= suffix_bytes());
        assert(stem_of(system@) =~= stem);
        assert(!has_pair(stem, b'-')) by {
            assert forall|i: int| 1 <= i < 6 implies !#[trigger] pair_at(stem, i, b'-') by {}
        }
        assert(!has_pair(stem, b'.')) by {
            assert forall|i: int| 1 <= i < 6 implies !#[trigger] pair_at(stem, i, b'.') by {}
        }
        assert(allowed(stem[0]) && allowed(stem[1]) && allowed(stem[2]) && allowed(stem[3])
            && allowed(stem[4]) && allowed(stem[5]));
    }
    let r = slice_cgroup_path(&system);
    assert(r == Err::<Vec<u8>, SliceError>(SliceError::Reserved));
}

}
