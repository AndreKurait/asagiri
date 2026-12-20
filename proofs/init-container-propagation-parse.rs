use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Which propagation a flag word names: rprivate 0, private 1, rslave 2,
// slave 3, rshared 4, shared 5; 6 for every other word.
spec fn word_kind(s: &str) -> int {
    if s@ == "rprivate"@ {
        0
    } else if s@ == "private"@ {
        1
    } else if s@ == "rslave"@ {
        2
    } else if s@ == "slave"@ {
        3
    } else if s@ == "rshared"@ {
        4
    } else if s@ == "shared"@ {
        5
    } else {
        6
    }
}

// The flag at i is a propagation word.
spec fn names(flags: Seq<&str>, i: int) -> bool {
    word_kind(flags[i]) < 6
}

// The propagation words among the first n flags all name the same one.
spec fn agree(flags: Seq<&str>, n: int) -> bool {
    forall|a: int, b: int| 0 <= a < n && 0 <= b < n && names(flags, a) && names(flags, b)
        ==> #[trigger] word_kind(flags[a]) == #[trigger] word_kind(flags[b])
}

fn propagation_word(flags: &[&str]) -> (result: Result<Option<usize>, usize>)
    ensures
        agree(flags@, flags@.len() as int) && (forall|i: int| 0 <= i < flags@.len() ==> !#[trigger] names(flags@, i))
            ==> result == Ok::<Option<usize>, usize>(None),
        forall|i: int| 0 <= i < flags@.len() && agree(flags@, flags@.len() as int) && names(flags@, i)
            ==> result == Ok::<Option<usize>, usize>(Some(word_kind(#[trigger] flags@[i]) as usize)),
        !agree(flags@, flags@.len() as int) ==> (match result {
            Err(i) => i < flags@.len() && names(flags@, i as int) && agree(flags@, i as int) && !agree(flags@, i + 1),
            Ok(_) => false,
        }),
        match result {
            Ok(Some(word)) => word < 6,
            _ => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("rprivate");
        reveal_strlit("private");
        reveal_strlit("rslave");
        reveal_strlit("slave");
        reveal_strlit("rshared");
        reveal_strlit("shared");
        reveal_strlit("ro");
        reveal_strlit("bind");
    }
    let empty: [&str; 0] = [];
    let r = propagation_word(&empty);
    assert(r == Ok::<Option<usize>, usize>(None));
    let plain: [&str; 2] = ["ro", "bind"];
    let r = propagation_word(&plain);
    assert(r == Ok::<Option<usize>, usize>(None)) by {
        assert(!names(plain@, 0));
        assert(!names(plain@, 1));
    }
    let slave: [&str; 3] = ["ro", "rslave", "rslave"];
    let r = propagation_word(&slave);
    assert(r == Ok::<Option<usize>, usize>(Some(2))) by {
        assert(names(slave@, 1));
        assert(!names(slave@, 0));
    }
    let shared: [&str; 1] = ["shared"];
    let r = propagation_word(&shared);
    assert(r == Ok::<Option<usize>, usize>(Some(5))) by {
        assert(names(shared@, 0));
    }
    let conflict: [&str; 3] = ["rslave", "ro", "rshared"];
    let r = propagation_word(&conflict);
    assert(r == Err::<Option<usize>, usize>(2)) by {
        assert(names(conflict@, 0));
        assert(!names(conflict@, 1));
        assert(names(conflict@, 2));
        assert(word_kind(conflict@[0]) != word_kind(conflict@[2]));
        assert(!agree(conflict@, 3));
    }
    let close: [&str; 2] = ["private", "rprivate"];
    let r = propagation_word(&close);
    assert(r == Err::<Option<usize>, usize>(1)) by {
        assert(word_kind(close@[0]) != word_kind(close@[1]));
        assert(!agree(close@, 2));
    }
}

}
