use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:frame */

/* EXECUTABLE_ITEMS:list */

// The value `u32::from_le_bytes` reads from four bytes.
spec fn le32(b0: u8, b1: u8, b2: u8, b3: u8) -> u32 {
    (b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32)
}

// That value as a number: the first byte is the least significant.
proof fn le32_value(b0: u8, b1: u8, b2: u8, b3: u8)
    ensures le32(b0, b1, b2, b3) as int == b0 as int + 256 * b1 as int + 65536 * b2 as int + 16777216 * b3 as int,
{
    assert((b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32)
        == (b0 as u32) + (b1 as u32) * 256 + (b2 as u32) * 65536 + (b3 as u32) * 16777216) by (bit_vector);
}

// MAX_FRAME is 1 MiB.
proof fn max_frame_is_one_mib()
    ensures MAX_FRAME == 1048576,
{
    assert(1usize << 20usize == 1048576usize) by (bit_vector);
}

// The item at from..to passes the caller's check: the check can not have answered false there
// (the check is a function of the range, see the requires of list_end).
spec fn item_ok<F: Fn(usize, usize) -> bool>(valid: F, from: int, to: int) -> bool {
    !valid.ensures((from as usize, to as usize), false)
}

// What reading `left` items from `pos` gives: the end of the last item, or the first error.
spec fn walk<F: Fn(usize, usize) -> bool>(valid: F, b: Seq<u8>, pos: int, left: nat) -> Result<int, DecodeError>
    decreases left,
{
    if left == 0 {
        Ok(pos)
    } else if pos + 4 > b.len() {
        Err(DecodeError::Truncated)
    } else {
        let end = pos + 4 + le32(b[pos], b[pos + 1], b[pos + 2], b[pos + 3]) as int;
        if end > b.len() {
            Err(DecodeError::Truncated)
        } else if !item_ok(valid, pos + 4, end) {
            Err(DecodeError::BadUtf8)
        } else {
            walk(valid, b, end, (left - 1) as nat)
        }
    }
}

// The plain-frame check, bound here because its file holds DecodeError
// (its full contract is proto-lib-frame-len).
fn frame_len(header: &[u8; 4]) -> (result: Result<usize, DecodeError>)
    ensures
        2 <= le32(header[0], header[1], header[2], header[3]) <= MAX_FRAME - 4
            ==> result == Ok::<usize, DecodeError>((le32(header[0], header[1], header[2], header[3]) + 4) as usize),
        match result { Ok(total) => 6 <= total <= MAX_FRAME, Err(_) => true },
{
/* EXECUTABLE_BODY:frame */
}

fn list_end(buf: &[u8], start: usize, count: u32, valid: impl Fn(usize, usize) -> bool) -> (result: Result<usize, crate::DecodeError>)
    requires
        // The check may be called on every range inside the buffer (the decoder slices buf[from..to]).
        forall|from: usize, to: usize| from <= to <= buf@.len() ==> #[trigger] valid.requires((from, to)),
        // The check answers as a function of the range (production: `str::from_utf8(&buf[from..to]).is_ok()`).
        forall|from: usize, to: usize, r: bool, q: bool|
            #[trigger] valid.ensures((from, to), r) && #[trigger] valid.ensures((from, to), q) ==> r == q,
    ensures
        // The result is exactly the walk: the end of the last item, or the first error on the way.
        match result {
            Ok(end) => walk(valid, buf@, start as int, count as nat) == Ok::<int, DecodeError>(end as int),
            Err(e) => walk(valid, buf@, start as int, count as nat) == Err::<int, DecodeError>(e),
        },
        // An empty list ends where it starts; otherwise every item took at least its four length bytes,
        // all inside the buffer.
        match result {
            Ok(end) => (count == 0 && end == start) || (count > 0 && start + 4 * count <= end <= buf@.len()),
            Err(e) => e == DecodeError::Truncated || e == DecodeError::BadUtf8,
        },
{
/* EXECUTABLE_BODY:list */
}

fn main() {
    proof {
        max_frame_is_one_mib();
        le32_value(2, 0, 0, 0); le32_value(0, 0, 0, 0); le32_value(5, 0, 0, 0); le32_value(1, 0, 0, 0);
    }
    let plain = frame_len(&[2, 0, 0, 0]);
    assert(plain == Ok::<usize, DecodeError>(6));

    let all = |from: usize, to: usize| -> (r: bool) ensures r == true { true };

    // "hi" and "": the second item's empty body ends exactly at the end of the buffer.
    let two = [2u8, 0, 0, 0, 104, 105, 0, 0, 0, 0];
    let r = list_end(&two, 0, 2, all);
    assert(two@ =~= seq![2u8, 0, 0, 0, 104, 105, 0, 0, 0, 0]);
    reveal_with_fuel(walk, 3);
    assert(r == Ok::<usize, DecodeError>(10));

    // An empty list, even past the end of the buffer.
    let r = list_end(&two, 3, 0, all);
    assert(r == Ok::<usize, DecodeError>(3));
    let r = list_end(&two, 100, 0, all);
    assert(r == Ok::<usize, DecodeError>(100));

    // One item longer than what is left.
    let short = [5u8, 0, 0, 0, 1, 2];
    let r = list_end(&short, 0, 1, all);
    assert(short@ =~= seq![5u8, 0, 0, 0, 1, 2]);
    assert(r == Err::<usize, DecodeError>(DecodeError::Truncated));

    // Fewer than four length bytes.
    let three = [1u8, 0, 0];
    let r = list_end(&three, 0, 1, all);
    assert(r == Err::<usize, DecodeError>(DecodeError::Truncated));

    // A count of u32::MAX with one item stops at the second.
    let one = [0u8, 0, 0, 0];
    let r = list_end(&one, 0, u32::MAX, all);
    assert(one@ =~= seq![0u8, 0, 0, 0]);
    assert(r == Err::<usize, DecodeError>(DecodeError::Truncated));

    // A start whose length prefix would overflow usize.
    let r = list_end(&one, usize::MAX - 1, 1, all);
    assert(r == Err::<usize, DecodeError>(DecodeError::Truncated));
}

}
