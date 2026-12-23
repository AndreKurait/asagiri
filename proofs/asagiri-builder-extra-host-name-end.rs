use vstd::prelude::*;

verus! {

// `:` or `=`.
spec fn sep_byte(b: u8) -> bool {
    b == 58 || b == 61
}

// An ASCII control byte, `,` or space.
spec fn bad_name_byte(b: u8) -> bool {
    b < 32 || b == 127 || b == 44 || b == 32
}

// s is the first `:` or `=` of h.
spec fn first_sep(h: Seq<u8>, s: int) -> bool {
    0 <= s < h.len() && sep_byte(h[s]) && forall|k: int| 0 <= k < s ==> !sep_byte(#[trigger] h[k])
}

// h[..s] has no control byte, `,` or space.
spec fn clean_name(h: Seq<u8>, s: int) -> bool {
    forall|k: int| 0 <= k < s ==> !bad_name_byte(#[trigger] h[k])
}

fn extra_host_name_end(h: &[u8]) -> (result: Option<usize>)
    ensures
        match result {
            Some(s) => first_sep(h@, s as int) && s > 0 && clean_name(h@, s as int),
            None => forall|s: int| #[trigger] first_sep(h@, s) ==> s == 0 || !clean_name(h@, s),
        },
        match result {
            Some(s) => forall|k: int| 0 <= k < s ==> h@[k] != 44u8 && h@[k] != 10u8 && h@[k] != 13u8 && h@[k] != 0u8 && h@[k] != 61u8 && h@[k] != 58u8 && #[trigger] h@[k] != 32u8,
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let db: [u8; 5] = [b'd', b'b', b':', b'1', b'0'];
    let r = extra_host_name_end(&db);
    assert(r == Some(2usize)) by {
        assert(first_sep(db@, 2));
        assert(clean_name(db@, 2));
    }
    let eq_first: [u8; 4] = [b'a', b'=', b'b', b':'];
    let r = extra_host_name_end(&eq_first);
    assert(r == Some(1usize)) by {
        assert(first_sep(eq_first@, 1));
        assert(clean_name(eq_first@, 1));
    }
    let empty_name: [u8; 3] = [b':', b'1', b'0'];
    let r = extra_host_name_end(&empty_name);
    assert(r is None) by {
        assert(first_sep(empty_name@, 0));
        if r is Some {
            assert(empty_name@[0] == b':');
        }
    }
    let comma: [u8; 5] = [b'a', b',', b'b', b':', b'1'];
    let r = extra_host_name_end(&comma);
    assert(r is None) by {
        assert(first_sep(comma@, 3));
        assert(!clean_name(comma@, 3)) by { assert(bad_name_byte(comma@[1])); }
        if r is Some {
            let s = r->Some_0;
            assert(s == 3) by {
                if s < 3 { assert(!sep_byte(comma@[s as int])); }
                if s > 3 { assert(!sep_byte(comma@[3])); }
            }
        }
    }
    let tab: [u8; 3] = [b'\t', b':', b'1'];
    let r = extra_host_name_end(&tab);
    assert(r is None) by {
        if r is Some {
            let s = r->Some_0;
            assert(!bad_name_byte(tab@[0]));
        }
    }
    let none: [u8; 2] = [b'd', b'b'];
    let r = extra_host_name_end(&none);
    assert(r is None);
}

}
