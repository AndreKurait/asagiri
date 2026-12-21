use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// A UTF-8 continuation byte, 10xxxxxx: never the first byte of a character.
spec fn continuation(b: u8) -> bool {
    0x80 <= b <= 0xbf
}

// The largest index at most i that is 0 or holds no continuation byte.
spec fn start_at_or_below(text: Seq<u8>, i: int) -> int
    decreases i,
{
    if i <= 0 {
        0
    } else if continuation(text[i]) {
        start_at_or_below(text, i - 1)
    } else {
        i
    }
}

fn first_cut(text: &[u8], max: usize) -> (result: Option<usize>)
    ensures
        text@.len() <= max ==> result == None::<usize>,
        text@.len() > max ==> result == Some(start_at_or_below(text@, max as int) as usize),
        match result {
            // What is kept is at most max bytes, ends before a character start, and
            // every byte between the cut and max continues the character cut off.
            Some(to) => to <= max && to < text@.len()
                && (to == 0 || !continuation(text@[to as int]))
                && forall|k: int| to < k <= max ==> continuation(#[trigger] text@[k]),
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Fits: nothing is cut, even exactly at the limit.
    let ab = [b'a', b'b'];
    let fits = first_cut(&ab, 2);
    assert(fits == None::<usize>);
    let empty: [u8; 0] = [];
    let nothing = first_cut(&empty, 0);
    assert(nothing == None::<usize>);
    // One byte over, ASCII: cut at max.
    let abc = [b'a', b'b', b'c'];
    let cut = first_cut(&abc, 2);
    assert(cut == Some(2usize));
    // max 0 keeps nothing.
    let none_kept = first_cut(&abc, 0);
    assert(none_kept == Some(0usize));
    // "a€b": € is e2 82 ac; a limit inside it backs up to its first byte.
    let euro = [b'a', 0xe2u8, 0x82u8, 0xacu8, b'b'];
    let inside = first_cut(&euro, 3);
    assert(inside == Some(1usize));
    let after = first_cut(&euro, 4);
    assert(after == Some(4usize));
}

}
