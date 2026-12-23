use vstd::prelude::*;

verus! {

// The value of the first `end` bytes as a decimal number; None when one is
// not an ASCII digit or the value does not fit in u64.
spec fn decimal(s: Seq<u8>, end: int) -> Option<int>
    decreases end,
{
    if end <= 0 {
        Some(0)
    } else {
        match decimal(s, end - 1) {
            None => None,
            Some(previous) => {
                let b = s[end - 1];
                let next = previous * 10 + (b as int - b'0' as int);
                if !(b'0' <= b <= b'9') || next > u64::MAX {
                    None
                } else {
                    Some(next)
                }
            },
        }
    }
}

// The number a whole digit string means: nonempty, every byte a digit, at most u64::MAX.
spec fn number(s: Seq<u8>) -> Option<int> {
    if s.len() == 0 { None } else { decimal(s, s.len() as int) }
}

// How many MiB `n` of the unit are, rounded down.
spec fn in_mib(n: int, unit: Seq<u8>) -> Option<int> {
    if unit.len() == 0 {
        Some(n / 1048576)
    } else if unit.len() != 1 {
        None
    } else if unit[0] == b'T' {
        Some(n * 1048576)
    } else if unit[0] == b'G' {
        Some(n * 1024)
    } else if unit[0] == b'M' {
        Some(n)
    } else if unit[0] == b'K' {
        Some(n / 1024)
    } else {
        None
    }
}

// A digit string's size in MiB, when it is a number, the unit is known and the size fits in u64.
spec fn size(digits: Seq<u8>, unit: Seq<u8>) -> Option<int> {
    match number(digits) {
        None => None,
        Some(n) => match in_mib(n, unit) {
            None => None,
            Some(m) => if m <= u64::MAX { Some(m) } else { None },
        },
    }
}

// A rejected prefix cannot be repaired by more bytes.
proof fn stays_rejected(s: Seq<u8>, at: int, end: int)
    requires
        0 <= at <= end,
        decimal(s, at) == None::<int>,
    ensures
        decimal(s, end) == None::<int>,
    decreases end - at,
{
    if at < end {
        stays_rejected(s, at, end - 1);
    }
}

fn size_mib(digits: &[u8], unit: &[u8]) -> (result: Option<u64>)
    ensures
        match result {
            Some(m) => size(digits@, unit@) == Some(m as int),
            None => size(digits@, unit@) == None::<int>,
        },
        number(digits@) == None::<int> ==> result == None::<u64>,
        unit@.len() > 1 ==> result == None::<u64>,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let g: [u8; 2] = [b'3', b'2'];
    let unit: [u8; 1] = [b'G'];
    assert(decimal(g@, 0) == Some(0int));
    assert(decimal(g@, 1) == Some(3int));
    assert(decimal(g@, 2) == Some(32int));
    let r = size_mib(&g, &unit);
    assert(r == Some(32768u64));
    let m: [u8; 4] = [b'8', b'1', b'9', b'2'];
    let unit: [u8; 1] = [b'M'];
    assert(decimal(m@, 0) == Some(0int));
    assert(decimal(m@, 1) == Some(8int));
    assert(decimal(m@, 2) == Some(81int));
    assert(decimal(m@, 3) == Some(819int));
    assert(decimal(m@, 4) == Some(8192int));
    let r = size_mib(&m, &unit);
    assert(r == Some(8192u64));
    let four: [u8; 1] = [b'4'];
    let unit: [u8; 1] = [b'G'];
    assert(decimal(four@, 0) == Some(0int));
    assert(decimal(four@, 1) == Some(4int));
    let r = size_mib(&four, &unit);
    assert(r == Some(4096u64));
    let unit: [u8; 1] = [b'K'];
    let r = size_mib(&four, &unit);
    assert(r == Some(0u64));
    let unit: [u8; 0] = [];
    let r = size_mib(&four, &unit);
    assert(r == Some(0u64));
    let unit: [u8; 1] = [b'T'];
    let r = size_mib(&four, &unit);
    assert(r == Some(4194304u64));
    let unit: [u8; 1] = [b'P'];
    let r = size_mib(&four, &unit);
    assert(r == None::<u64>);
    let unit: [u8; 2] = [b'G', b'G'];
    let r = size_mib(&four, &unit);
    assert(r == None::<u64>);
    // "lots": no digits.
    let none: [u8; 0] = [];
    let unit: [u8; 4] = [b'L', b'O', b'T', b'S'];
    let r = size_mib(&none, &unit);
    assert(r == None::<u64>);
    let unit: [u8; 0] = [];
    let r = size_mib(&none, &unit);
    assert(r == None::<u64>);
    let sign: [u8; 2] = [b'+', b'4'];
    let unit: [u8; 1] = [b'G'];
    let r = size_mib(&sign, &unit);
    assert(decimal(sign@, 0) == Some(0int));
    assert(decimal(sign@, 1) == None::<int>);
    assert(r == None::<u64>);
    // 2^44 terabytes is 2^64 MiB: no longer 0.
    let huge: [u8; 14] = [b'1', b'7', b'5', b'9', b'2', b'1', b'8', b'6', b'0', b'4', b'4', b'4', b'1', b'6'];
    let unit: [u8; 1] = [b'T'];
    assert(decimal(huge@, 0) == Some(0int));
    assert(decimal(huge@, 1) == Some(1int));
    assert(decimal(huge@, 2) == Some(17int));
    assert(decimal(huge@, 3) == Some(175int));
    assert(decimal(huge@, 4) == Some(1759int));
    assert(decimal(huge@, 5) == Some(17592int));
    assert(decimal(huge@, 6) == Some(175921int));
    assert(decimal(huge@, 7) == Some(1759218int));
    assert(decimal(huge@, 8) == Some(17592186int));
    assert(decimal(huge@, 9) == Some(175921860int));
    assert(decimal(huge@, 10) == Some(1759218604int));
    assert(decimal(huge@, 11) == Some(17592186044int));
    assert(decimal(huge@, 12) == Some(175921860444int));
    assert(decimal(huge@, 13) == Some(1759218604441int));
    assert(decimal(huge@, 14) == Some(17592186044416int));
    let r = size_mib(&huge, &unit);
    assert(r == None::<u64>);
    // The largest number of terabytes that fits.
    let most: [u8; 14] = [b'1', b'7', b'5', b'9', b'2', b'1', b'8', b'6', b'0', b'4', b'4', b'4', b'1', b'5'];
    assert(decimal(most@, 0) == Some(0int));
    assert(decimal(most@, 1) == Some(1int));
    assert(decimal(most@, 2) == Some(17int));
    assert(decimal(most@, 3) == Some(175int));
    assert(decimal(most@, 4) == Some(1759int));
    assert(decimal(most@, 5) == Some(17592int));
    assert(decimal(most@, 6) == Some(175921int));
    assert(decimal(most@, 7) == Some(1759218int));
    assert(decimal(most@, 8) == Some(17592186int));
    assert(decimal(most@, 9) == Some(175921860int));
    assert(decimal(most@, 10) == Some(1759218604int));
    assert(decimal(most@, 11) == Some(17592186044int));
    assert(decimal(most@, 12) == Some(175921860444int));
    assert(decimal(most@, 13) == Some(1759218604441int));
    assert(decimal(most@, 14) == Some(17592186044415int));
    let r = size_mib(&most, &unit);
    assert(r == Some(18446744073708503040u64));
    // One more than u64::MAX bytes is no number.
    let over: [u8; 20] = [b'1', b'8', b'4', b'4', b'6', b'7', b'4', b'4', b'0', b'7', b'3', b'7', b'0', b'9', b'5', b'5', b'1', b'6', b'1', b'6'];
    let unit: [u8; 0] = [];
    assert(decimal(over@, 0) == Some(0int));
    assert(decimal(over@, 1) == Some(1int));
    assert(decimal(over@, 2) == Some(18int));
    assert(decimal(over@, 3) == Some(184int));
    assert(decimal(over@, 4) == Some(1844int));
    assert(decimal(over@, 5) == Some(18446int));
    assert(decimal(over@, 6) == Some(184467int));
    assert(decimal(over@, 7) == Some(1844674int));
    assert(decimal(over@, 8) == Some(18446744int));
    assert(decimal(over@, 9) == Some(184467440int));
    assert(decimal(over@, 10) == Some(1844674407int));
    assert(decimal(over@, 11) == Some(18446744073int));
    assert(decimal(over@, 12) == Some(184467440737int));
    assert(decimal(over@, 13) == Some(1844674407370int));
    assert(decimal(over@, 14) == Some(18446744073709int));
    assert(decimal(over@, 15) == Some(184467440737095int));
    assert(decimal(over@, 16) == Some(1844674407370955int));
    assert(decimal(over@, 17) == Some(18446744073709551int));
    assert(decimal(over@, 18) == Some(184467440737095516int));
    assert(decimal(over@, 19) == Some(1844674407370955161int));
    assert(decimal(over@, 20) == None::<int>);
    let r = size_mib(&over, &unit);
    assert(r == None::<u64>);
}

}
