use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

// The bytes of `--iidfile=`.
spec fn flag_bytes() -> Seq<u8> {
    encode_utf8("--iidfile="@)
}

// `--iidfile=<value>`: the argument's bytes start with those of `--iidfile=`.
spec fn is_joined(a: Seq<char>) -> bool {
    encode_utf8(a).len() >= 10 && encode_utf8(a).subrange(0, 10) == flag_bytes()
}

// A bare `--iidfile`, whose value is the next argument.
spec fn is_bare(a: Seq<char>) -> bool {
    a == "--iidfile"@
}

// Where the value is, looking from argument `i` on: the first argument in
// either form decides.
spec fn found(args: Seq<String>, i: int) -> Option<(usize, usize)>
    decreases args.len() - i,
{
    if i < 0 || i >= args.len() {
        None
    } else if is_joined(args[i]@) {
        Some((i as usize, 10usize))
    } else if is_bare(args[i]@) {
        if i + 1 < args.len() { Some(((i + 1) as usize, 0usize)) } else { None }
    } else {
        found(args, i + 1)
    }
}

fn iidfile_at(args: &[String]) -> (result: Option<(usize, usize)>)
    ensures
        result == found(args@, 0),
        result matches Some((i, at)) ==> i < args@.len() && (at == 0 || at == 10) && at <= encode_utf8(args@[i as int]@).len(),
        result matches Some((i, at)) ==> (at == 10 ==> is_joined(args@[i as int]@)),
        result matches Some((i, at)) ==> (at == 0 ==> i >= 1 && is_bare(args@[i - 1]@)),
        (forall|j: int| 0 <= j < args@.len() ==> !is_joined(#[trigger] args@[j]@) && !is_bare(args@[j]@)) ==> result is None,
{
/* EXECUTABLE_BODY */
}

fn one(a: &str) -> (v: Vec<String>)
    ensures v@.len() == 1, v@[0]@ == a@,
{
    let mut v: Vec<String> = Vec::new();
    v.push(a.to_string());
    v
}

fn main() {
    proof {
        reveal_strlit("--iidfile=");
        is_ascii_chars_encode_utf8("--iidfile="@);
        reveal_strlit("--iidfile");
        reveal_strlit("--iidfile=/y");
        is_ascii_chars_encode_utf8("--iidfile=/y"@);
        reveal_strlit("/x");
        reveal_strlit(".");
        is_ascii_chars_encode_utf8("."@);
        is_ascii_chars_encode_utf8("/x"@);
        is_ascii_chars_encode_utf8("--iidfile"@);
    }
    // --iidfile /x .
    let mut spaced = one("--iidfile");
    spaced.push("/x".to_string());
    spaced.push(".".to_string());
    proof {
        assert(!is_joined(spaced@[0]@));
        reveal_with_fuel(found, 2);
    }
    let r = iidfile_at(spaced.as_slice());
    assert(r == Some((1usize, 0usize)));
    // --iidfile=/y .
    let mut glued = one("--iidfile=/y");
    glued.push(".".to_string());
    proof {
        assert(encode_utf8(glued@[0]@).subrange(0, 10) =~= flag_bytes());
        reveal_with_fuel(found, 2);
    }
    let r = iidfile_at(glued.as_slice());
    assert(r == Some((0usize, 10usize)));
    // .
    let dot = one(".");
    proof {
        reveal_with_fuel(found, 3);
        assert(!is_joined(dot@[0]@));
        assert(!is_bare(dot@[0]@)) by {
            assert(dot@[0]@.len() != "--iidfile"@.len());
        }
    }
    let r = iidfile_at(dot.as_slice());
    assert(r is None);
    // A bare --iidfile last has no value.
    let last = one("--iidfile");
    proof {
        assert(!is_joined(last@[0]@));
        reveal_with_fuel(found, 2);
    }
    let r = iidfile_at(last.as_slice());
    assert(r is None);
    // Nothing at all.
    let empty: Vec<String> = Vec::new();
    let r = iidfile_at(empty.as_slice());
    assert(r is None);
}

}
