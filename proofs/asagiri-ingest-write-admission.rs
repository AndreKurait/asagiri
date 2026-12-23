use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Where the write would end, as a mathematical integer.
spec fn end_of(offset: i64, len: usize) -> int {
    offset as int + len as int
}

fn write_admission(offset: i64, total: i64, len: usize, max_blob: u64) -> (result: WriteAdmission)
    ensures
        (result == WriteAdmission::PastTotal) <==> (total > 0 && end_of(offset, len) > total),
        (result == WriteAdmission::TooLarge) <==> (!(total > 0 && end_of(offset, len) > total) && (offset < 0 || end_of(offset, len) > max_blob)),
        (result == WriteAdmission::Accepted) <==> (0 <= offset && end_of(offset, len) <= max_blob && (total > 0 ==> end_of(offset, len) <= total)),
        result == WriteAdmission::Accepted ==> end_of(offset, len) <= max_blob,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let limit: u64 = 1099511627776;
    // Within a declared total, ending exactly on it.
    let r = write_admission(5, 10, 5, limit);
    assert(r == WriteAdmission::Accepted);
    // One byte past it.
    let r = write_admission(5, 10, 6, limit);
    assert(r == WriteAdmission::PastTotal);
    // No total declared: only the limit counts.
    let r = write_admission(0, 0, 1000, limit);
    assert(r == WriteAdmission::Accepted);
    let r = write_admission(1099511627776, 0, 0, limit);
    assert(r == WriteAdmission::Accepted);
    let r = write_admission(1099511627776, 0, 1, limit);
    assert(r == WriteAdmission::TooLarge);
    // A negative total counts as not declared.
    let r = write_admission(0, -1, 1, limit);
    assert(r == WriteAdmission::Accepted);
    // A negative offset is refused.
    let r = write_admission(-1, 0, 1, limit);
    assert(r == WriteAdmission::TooLarge);
    // The largest values wrap nothing.
    let r = write_admission(i64::MAX, i64::MAX, usize::MAX, u64::MAX);
    assert(r == WriteAdmission::PastTotal);
    let r = write_admission(i64::MAX, 0, usize::MAX, u64::MAX);
    assert(r == WriteAdmission::Accepted || r == WriteAdmission::TooLarge);
    let r = write_admission(0, 0, 0, 0);
    assert(r == WriteAdmission::Accepted);
}

}
