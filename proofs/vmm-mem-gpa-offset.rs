use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The guest range [gpa, gpa + len) lies inside guest RAM [RAM_BASE, RAM_BASE + size).
spec fn inside(gpa: int, len: int, size: int) -> bool {
    RAM_BASE <= gpa && gpa + len <= RAM_BASE + size
}

fn gpa_offset(gpa: u64, len: usize, size: usize) -> (result: Option<usize>)
    ensures
        result is Some <==> inside(gpa as int, len as int, size as int),
        match result {
            Some(off) => off as int == gpa as int - RAM_BASE,
            None => true,
        },
        match result {
            Some(off) => off as int + len as int <= size as int,
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let first = gpa_offset(0x8000_0000, 1, 16384);
    assert(first == Some(0usize));
    let below = gpa_offset(0x7FFF_FFFF, 1, 16384);
    assert(below == None::<usize>);
    let last_byte = gpa_offset(0x8000_3FFF, 1, 16384);
    assert(last_byte == Some(16383usize));
    let past_end = gpa_offset(0x8000_3FFF, 2, 16384);
    assert(past_end == None::<usize>);
    let empty_at_end = gpa_offset(0x8000_4000, 0, 16384);
    assert(empty_at_end == Some(16384usize));
    let no_ram = gpa_offset(0x8000_0000, 1, 0);
    assert(no_ram == None::<usize>);
    let wraps = gpa_offset(0x8000_0001, usize::MAX, usize::MAX);
    assert(wraps == None::<usize>);
    let top = gpa_offset(u64::MAX, usize::MAX, usize::MAX);
    assert(top == None::<usize>);
}

}
