use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The kind a first field of one byte names.
spec fn kind_of(b: u8) -> Option<Kind> {
    if b == b'l' { Some(Kind::Layer) } else if b == b'c' { Some(Kind::Container) } else if b == b'v' { Some(Kind::Volume) } else { None }
}

// The first space at or after `from`, or the length when there is none.
spec fn first_space(s: Seq<u8>, from: int) -> int
    decreases s.len() - from,
{
    if from >= s.len() { s.len() as int } else if s[from] == b' ' { from } else { first_space(s, from + 1) }
}

// The decimal value of s[start..end], None for an empty run, a non-digit or a value past u64::MAX.
spec fn decimal(s: Seq<u8>, start: int, end: int) -> Option<int>
    decreases end - start,
{
    if end <= start {
        Some(0)
    } else {
        match decimal(s, start, end - 1) {
            None => None,
            Some(previous) => {
                let b = s[end - 1];
                let next = previous * 10 + (b as int - b'0' as int);
                if !(b'0' <= b <= b'9') || next > u64::MAX { None } else { Some(next) }
            },
        }
    }
}

// What `str::parse::<u64>` accepts from `from` to the end: one optional '+', then at least one digit.
spec fn number(s: Seq<u8>, from: int) -> Option<int> {
    let start = if from < s.len() && s[from] == b'+' { from + 1 } else { from };
    if start >= s.len() { None } else { decimal(s, start, s.len() as int) }
}

// A usage line: kind byte, space, a name without spaces, space, the size.
spec fn usage(s: Seq<u8>) -> Option<(Kind, int, int)> {
    if s.len() < 2 || s[1] != b' ' || kind_of(s[0]) is None {
        None
    } else {
        let end = first_space(s, 2);
        match number(s, end + 1) {
            Some(v) => if end < s.len() { Some((kind_of(s[0])->0, end, v)) } else { None },
            None => None,
        }
    }
}

proof fn lemma_first_space(s: Seq<u8>, from: int)
    requires 0 <= from <= s.len(),
    ensures
        from <= first_space(s, from) <= s.len(),
        first_space(s, from) < s.len() ==> s[first_space(s, from)] == b' ',
        forall|k: int| from <= k < first_space(s, from) ==> s[k] != b' ',
    decreases s.len() - from,
{
    if from < s.len() && s[from] != b' ' {
        lemma_first_space(s, from + 1);
    }
}

proof fn lemma_rejected_stays(s: Seq<u8>, start: int, at: int, end: int)
    requires start <= at <= end, decimal(s, start, at) is None,
    ensures decimal(s, start, end) is None,
    decreases end - at,
{
    if at < end {
        lemma_rejected_stays(s, start, at, end - 1);
    }
}

fn usage_line(line: &[u8]) -> (result: Option<(Kind, usize, u64)>)
    requires
        line@.len() <= isize::MAX,
    ensures
        // Exactly the lines the old split and parse accepted, with their kind, name end and size.
        match result {
            Some((kind, end, value)) => usage(line@) == Some((kind, end as int, value as int)),
            None => usage(line@) is None,
        },
        // The name is line[2..end]: inside the line, followed by a space, and holding none.
        result matches Some((kind, end, value)) ==> 2 <= end < line@.len() && line@[end as int] == b' '
            && forall|k: int| 2 <= k < end ==> line@[k] != b' ',
{
/* EXECUTABLE_BODY */
}

fn main() {
    let layer: [u8; 6] = [b'l', b' ', b'a', b' ', b'4', b'2'];
    let r = usage_line(&layer);
    proof {
        assert(layer@[2] != b' ');
        assert(first_space(layer@, 3) == 3);
        assert(first_space(layer@, 2) == 3);
        assert(decimal(layer@, 4, 4) == Some(0int));
        assert(decimal(layer@, 4, 5) == Some(4int));
        assert(decimal(layer@, 4, 6) == Some(42int));
    }
    assert(r == Some((Kind::Layer, 3usize, 42u64)));
    // An empty name and a leading '+'.
    let plus: [u8; 5] = [b'v', b' ', b' ', b'+', b'7'];
    let r = usage_line(&plus);
    proof {
        assert(first_space(plus@, 2) == 2);
        assert(decimal(plus@, 4, 4) == Some(0int));
        assert(decimal(plus@, 4, 5) == Some(7int));
    }
    assert(r == Some((Kind::Volume, 2usize, 7u64)));
    // Another kind.
    let odd: [u8; 5] = [b'x', b' ', b'a', b' ', b'1'];
    let r = usage_line(&odd);
    assert(r is None);
    // No size.
    let short: [u8; 3] = [b'c', b' ', b'a'];
    let r = usage_line(&short);
    proof {
        assert(first_space(short@, 3) == 3);
        assert(first_space(short@, 2) == 3);
    }
    assert(r is None);
    // A sign alone.
    let sign: [u8; 5] = [b'c', b' ', b'a', b' ', b'+'];
    let r = usage_line(&sign);
    proof {
        assert(first_space(sign@, 3) == 3);
        assert(first_space(sign@, 2) == 3);
    }
    assert(r is None);
    // A fourth field.
    let extra: [u8; 7] = [b'c', b' ', b'a', b' ', b'1', b' ', b'2'];
    let r = usage_line(&extra);
    proof {
        assert(first_space(extra@, 3) == 3);
        assert(first_space(extra@, 2) == 3);
        assert(decimal(extra@, 4, 4) == Some(0int));
        assert(decimal(extra@, 4, 5) == Some(1int));
        assert(decimal(extra@, 4, 6) is None);
        lemma_rejected_stays(extra@, 4, 6, 7);
    }
    assert(r is None);
    let empty: [u8; 0] = [];
    let r = usage_line(&empty);
    assert(r is None);
}

}
