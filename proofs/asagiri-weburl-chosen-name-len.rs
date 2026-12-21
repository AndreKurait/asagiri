use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// `d` ends with `suffix`.
spec fn ends_with(d: Seq<u8>, suffix: Seq<u8>) -> bool {
    d.len() >= suffix.len() && forall|j: int| 0 <= j < suffix.len() ==> #[trigger] d[d.len() - suffix.len() + j] == suffix[j]
}

// `.asagiri.localhost` and `.asagiri.local`, written out.
spec fn dot_asagiri_localhost() -> Seq<u8> {
    seq![b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't']
}

spec fn dot_asagiri_local() -> Seq<u8> {
    seq![b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l']
}

// The name's length: without a `.asagiri.localhost`, else without a
// `.asagiri.local`, else all of it (str::strip_suffix tried in that order).
spec fn name_len(d: Seq<u8>) -> int {
    if ends_with(d, dot_asagiri_localhost()) {
        d.len() - 18
    } else if ends_with(d, dot_asagiri_local()) {
        d.len() - 14
    } else {
        d.len() as int
    }
}

fn chosen_name_len(d: &[u8]) -> (result: usize)
    ensures
        result as int == name_len(d@),
        result <= d@.len(),
        // Slicing the name there cannot split a UTF-8 character.
        result < d@.len() ==> d@[result as int] == b'.',
{
/* EXECUTABLE_BODY */
}

fn main() {
    let web_local: [u8; 17] = [b'w', b'e', b'b', b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l'];
    let r = chosen_name_len(&web_local);
    assert(r == 3) by {
        assert(web_local@.subrange(3, 17) =~= dot_asagiri_local());
        assert(!ends_with(web_local@, dot_asagiri_localhost()));
    }
    let x_localhost: [u8; 19] = [b'x', b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't'];
    let r = chosen_name_len(&x_localhost);
    assert(r == 1) by {
        assert(x_localhost@.subrange(1, 19) =~= dot_asagiri_localhost());
    }
    let bare: [u8; 14] = [b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l'];
    let r = chosen_name_len(&bare);
    assert(r == 0) by {
        assert(bare@.subrange(0, 14) =~= dot_asagiri_local());
    }
    let web: [u8; 3] = [b'w', b'e', b'b'];
    let r = chosen_name_len(&web);
    assert(r == 3);
    // Without its leading dot the suffix is part of the name.
    let no_dot: [u8; 13] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l'];
    let r = chosen_name_len(&no_dot);
    assert(r == 13);
    let upper: [u8; 16] = [b'a', b'.', b'A', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l', b'x'];
    let r = chosen_name_len(&upper);
    assert(r == 16) by {
        assert(upper@.subrange(2, 16)[13] != dot_asagiri_local()[13]);
    }
}

}
