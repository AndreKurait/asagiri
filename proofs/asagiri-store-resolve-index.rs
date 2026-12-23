use vstd::prelude::*;

verus! {

// `id` is a prefix of `key`.
spec fn starts(key: Seq<u8>, id: Seq<u8>) -> bool {
    id.len() <= key.len() && forall|t: int| 0 <= t < id.len() ==> key[t] == id[t]
}

// No key equals `id`.
spec fn no_exact(keys: Seq<&[u8]>, id: Seq<u8>) -> bool {
    forall|j: int| 0 <= j < keys.len() ==> keys[j]@ != id
}

// Key `i` is the only key `id` is a prefix of.
spec fn sole_prefix(keys: Seq<&[u8]>, id: Seq<u8>, i: int) -> bool {
    &&& 0 <= i < keys.len()
    &&& starts(keys[i]@, id)
    &&& forall|j: int| 0 <= j < keys.len() && j != i ==> !starts(#[trigger] keys[j]@, id)
}

fn resolve_index(keys: &[&[u8]], id: &[u8]) -> (result: Option<usize>)
    ensures
        id@.len() == 0 ==> result == None::<usize>,
        match result {
            Some(i) => i < keys@.len() && id@.len() > 0
                && (keys@[i as int]@ == id@ || (no_exact(keys@, id@) && sole_prefix(keys@, id@, i as int))),
            None => id@.len() == 0
                || (no_exact(keys@, id@) && forall|i: int| !sole_prefix(keys@, id@, i)),
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let abc1: &[u8] = &[b'a', b'b', b'c', b'1'];
    let abd2: &[u8] = &[b'a', b'b', b'd', b'2'];
    let keys = [abc1, abd2];
    let abc: &[u8] = &[b'a', b'b', b'c'];
    let r = resolve_index(&keys, abc);
    proof {
        assert(starts(keys@[0]@, abc@));
        assert(!starts(keys@[1]@, abc@)) by { assert(keys@[1]@[2] != abc@[2]); }
        assert(keys@[0]@ != abc@) by { assert(keys@[0]@.len() != abc@.len()); }
        assert(keys@[1]@ != abc@) by { assert(keys@[1]@.len() != abc@.len()); }
        assert(sole_prefix(keys@, abc@, 0));
    }
    assert(r == Some(0usize));
    let ab: &[u8] = &[b'a', b'b'];
    let r = resolve_index(&keys, ab);
    proof {
        assert(starts(keys@[0]@, ab@) && starts(keys@[1]@, ab@));
        assert(keys@[0]@ != ab@) by { assert(keys@[0]@.len() != ab@.len()); }
        assert(keys@[1]@ != ab@) by { assert(keys@[1]@.len() != ab@.len()); }
    }
    assert(r == None::<usize>);
    let r = resolve_index(&keys, abd2);
    assert(r == Some(1usize)) by {
        assert(keys@[0]@ != abd2@) by { assert(keys@[0]@[2] != abd2@[2]); }
    }
    let empty: &[u8] = &[];
    let r = resolve_index(&keys, empty);
    assert(r == None::<usize>);
}

}
