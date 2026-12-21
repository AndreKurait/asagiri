use vstd::prelude::*;

verus! {

/// The first index in from..to where `s` holds `b`, or `to` when none does.
spec fn find(s: Seq<u8>, b: u8, from: int, to: int) -> int
    decreases to - from,
{
    if from >= to {
        to
    } else if s[from] == b {
        from
    } else {
        find(s, b, from + 1, to)
    }
}

proof fn lemma_find(s: Seq<u8>, b: u8, from: int, to: int)
    requires
        from <= to,
    ensures
        from <= find(s, b, from, to) <= to,
    decreases to - from,
{
    if from < to && s[from] != b {
        lemma_find(s, b, from + 1, to);
    }
}

/// find, where the answer is known.
proof fn lemma_find_is(s: Seq<u8>, b: u8, from: int, to: int, k: int)
    requires
        from <= k <= to,
        forall|j: int| from <= j < k ==> s[j] != b,
        k == to || s[k] == b,
    ensures
        find(s, b, from, to) == k,
    decreases k - from,
{
    if from < k {
        lemma_find_is(s, b, from + 1, to, k);
    }
}

/// Where a number's digits start in from..to: after a '+' (43) if one leads.
spec fn plus(s: Seq<u8>, from: int, to: int) -> int {
    if from < to && s[from] == 43 { from + 1 } else { from }
}

/// The bytes from..to are decimal digits ('0' 48 to '9' 57).
spec fn digits(s: Seq<u8>, from: int, to: int) -> bool {
    forall|j: int| from <= j < to ==> 48 <= #[trigger] s[j] <= 57
}

/// The decimal value of the bytes from..n.
spec fn dec(s: Seq<u8>, from: int, n: int) -> int
    decreases n - from,
{
    if n <= from {
        0
    } else {
        dec(s, from, n - 1) * 10 + (s[n - 1] - 48)
    }
}

/// What str::parse gives for the unsigned number in from..to, before the
/// type's bound: an optional '+' and one or more digits.
spec fn num(s: Seq<u8>, from: int, to: int) -> Option<int> {
    let st = plus(s, from, to);
    if st == to || !digits(s, st, to) { None } else { Some(dec(s, st, to)) }
}

/// The key in from..to is "size" (115 105 122 101).
spec fn is_size(s: Seq<u8>, from: int, to: int) -> bool {
    to - from == 4 && s[from] == 115 && s[from + 1] == 105 && s[from + 2] == 122 && s[from + 3] == 101
}

/// pax_size of the lines from `at` on ('\n' is 10, ' ' 32, '=' 61).
spec fn pax_from(s: Seq<u8>, at: int) -> Option<int>
    decreases s.len() - at via pax_from_decreases
{
    if at < 0 || at >= s.len() {
        None
    } else {
        let end = find(s, 10, at, s.len() as int);
        let space = find(s, 32, at, end);
        let len = num(s, at, space);
        let eq = find(s, 61, space + 1, end);
        if end == at || space == end {
            None
        } else if len is None || len.unwrap() > usize::MAX || len.unwrap() == 0 || end - at != len.unwrap() - 1 {
            None
        } else if eq == end {
            None
        } else if is_size(s, space + 1, eq) {
            let v = num(s, eq + 1, end);
            if v is Some && v.unwrap() <= u64::MAX { v } else { None }
        } else if end == s.len() {
            None
        } else {
            pax_from(s, end + 1)
        }
    }
}

#[via_fn]
proof fn pax_from_decreases(s: Seq<u8>, at: int) {
    if !(at < 0 || at >= s.len()) {
        lemma_find(s, 10, at, s.len() as int);
    }
}

proof fn lemma_dec_nonneg(s: Seq<u8>, from: int, n: int)
    requires
        from <= n,
        digits(s, from, n),
    ensures
        0 <= dec(s, from, n),
    decreases n - from,
{
    if n > from {
        lemma_dec_nonneg(s, from, n - 1);
        assert(48 <= s[n - 1] <= 57);
    }
}

proof fn lemma_dec_grows(s: Seq<u8>, from: int, m: int, n: int)
    requires
        from <= m <= n,
        digits(s, from, n),
    ensures
        0 <= dec(s, from, m) <= dec(s, from, n),
    decreases n - m,
{
    lemma_dec_nonneg(s, from, m);
    if n > m {
        lemma_dec_grows(s, from, m, n - 1);
        lemma_dec_nonneg(s, from, n - 1);
        assert(48 <= s[n - 1] <= 57);
    }
}

/// A run of digits from..m already worth more than a bound leaves the whole
/// number from..to (if it is digits to the end) above it too.
proof fn lemma_dec_upto(s: Seq<u8>, from: int, m: int, to: int)
    requires
        from <= m <= to,
    ensures
        digits(s, from, to) ==> dec(s, from, m) <= dec(s, from, to),
{
    if digits(s, from, to) {
        lemma_dec_grows(s, from, m, to);
    }
}

/* EXECUTABLE_ITEMS */

fn pax_size(data: &[u8]) -> (result: Option<u64>)
    ensures
        match result {
            Some(v) => pax_from(data@, 0) == Some(v as int),
            None => pax_from(data@, 0) is None,
        },
{
/* EXECUTABLE_BODY */
}

// "9 size=5\n" is 5.
fn witness_one() {
    let one: [u8; 9] = [57, 32, 115, 105, 122, 101, 61, 53, 10];
    proof {
        lemma_find_is(one@, 10, 0, 9, 8);
        lemma_find_is(one@, 32, 0, 8, 1);
        lemma_find_is(one@, 61, 2, 8, 6);
        reveal_with_fuel(dec, 3);
        reveal_with_fuel(pax_from, 2);
    }
    let r_one = pax_size(&one);
    assert(r_one == Some(5u64));
}

// Another record first: "6 a=b\n9 size=7\n" is 7.
fn witness_second() {
    let second: [u8; 15] = [54, 32, 97, 61, 98, 10, 57, 32, 115, 105, 122, 101, 61, 55, 10];
    proof {
        lemma_find_is(second@, 10, 0, 15, 5);
        lemma_find_is(second@, 32, 0, 5, 1);
        lemma_find_is(second@, 61, 2, 5, 3);
        lemma_find_is(second@, 10, 6, 15, 14);
        lemma_find_is(second@, 32, 6, 14, 7);
        lemma_find_is(second@, 61, 8, 14, 12);
        reveal_with_fuel(dec, 3);
        reveal_with_fuel(pax_from, 3);
    }
    let r_second = pax_size(&second);
    assert(r_second == Some(7u64));
}

// The first size record wins.
fn witness_first_wins() {
    let first_wins: [u8; 18] = [57, 32, 115, 105, 122, 101, 61, 53, 10, 57, 32, 115, 105, 122, 101, 61, 55, 10];
    proof {
        lemma_find_is(first_wins@, 10, 0, 18, 8);
        lemma_find_is(first_wins@, 32, 0, 8, 1);
        lemma_find_is(first_wins@, 61, 2, 8, 6);
        reveal_with_fuel(dec, 3);
        reveal_with_fuel(pax_from, 2);
    }
    let r_first_wins = pax_size(&first_wins);
    assert(r_first_wins == Some(5u64));
}

// A last line without its newline, its length right without it, counts as tar-rs counts it.
fn witness_unended() {
    let unended: [u8; 8] = [57, 32, 115, 105, 122, 101, 61, 53];
    proof {
        lemma_find_is(unended@, 10, 0, 8, 8);
        lemma_find_is(unended@, 32, 0, 8, 1);
        lemma_find_is(unended@, 61, 2, 8, 6);
        reveal_with_fuel(dec, 3);
        reveal_with_fuel(pax_from, 2);
    }
    let r_unended = pax_size(&unended);
    assert(r_unended == Some(5u64));
}

// A "+" before the length is what str::parse takes.
fn witness_signed() {
    let signed: [u8; 11] = [43, 49, 50, 32, 115, 105, 122, 101, 61, 53, 54];
    proof {
        lemma_find_is(signed@, 10, 0, 11, 11);
        lemma_find_is(signed@, 32, 0, 11, 3);
        lemma_find_is(signed@, 61, 4, 11, 8);
        reveal_with_fuel(dec, 3);
        reveal_with_fuel(pax_from, 2);
    }
    let r_signed = pax_size(&signed);
    assert(r_signed == Some(56u64));
}

// An empty value is no number.
fn witness_empty_value() {
    let empty_value: [u8; 8] = [56, 32, 115, 105, 122, 101, 61, 10];
    proof {
        lemma_find_is(empty_value@, 10, 0, 8, 7);
        lemma_find_is(empty_value@, 32, 0, 7, 1);
        lemma_find_is(empty_value@, 61, 2, 7, 6);
        reveal_with_fuel(dec, 3);
        reveal_with_fuel(pax_from, 2);
    }
    let r_empty_value = pax_size(&empty_value);
    assert(r_empty_value is None);
}

// An empty line ends the search.
fn witness_empty_line() {
    let empty_line: [u8; 10] = [10, 57, 32, 115, 105, 122, 101, 61, 53, 10];
    proof {
        lemma_find_is(empty_line@, 10, 0, 10, 0);
        reveal_with_fuel(dec, 3);
        reveal_with_fuel(pax_from, 2);
    }
    let r_empty_line = pax_size(&empty_line);
    assert(r_empty_line is None);
}

// A length one short ends it.
fn witness_wrong_len() {
    let wrong_len: [u8; 9] = [56, 32, 115, 105, 122, 101, 61, 53, 10];
    proof {
        lemma_find_is(wrong_len@, 10, 0, 9, 8);
        lemma_find_is(wrong_len@, 32, 0, 8, 1);
        lemma_find_is(wrong_len@, 61, 2, 8, 6);
        reveal_with_fuel(dec, 3);
        reveal_with_fuel(pax_from, 2);
    }
    let r_wrong_len = pax_size(&wrong_len);
    assert(r_wrong_len is None);
}

// A record without "=" ends it.
fn witness_no_eq() {
    let no_eq: [u8; 15] = [53, 32, 97, 98, 99, 10, 57, 32, 115, 105, 122, 101, 61, 53, 10];
    proof {
        lemma_find_is(no_eq@, 10, 0, 15, 5);
        lemma_find_is(no_eq@, 32, 0, 5, 1);
        lemma_find_is(no_eq@, 61, 2, 5, 5);
        reveal_with_fuel(dec, 3);
        reveal_with_fuel(pax_from, 2);
    }
    let r_no_eq = pax_size(&no_eq);
    assert(r_no_eq is None);
}

// From the tar-rs test: a path record, then the size.
fn witness_tar_rs_path_then_size() {
    let tar_rs_path_then_size: [u8; 32] = [50, 48, 32, 112, 97, 116, 104, 61, 97, 47, 98, 47, 99, 47, 100, 47, 101, 47, 102, 10, 49, 50, 32, 115, 105, 122, 101, 61, 54, 48, 48, 10];
    proof {
        lemma_find_is(tar_rs_path_then_size@, 10, 0, 32, 19);
        lemma_find_is(tar_rs_path_then_size@, 32, 0, 19, 2);
        lemma_find_is(tar_rs_path_then_size@, 61, 3, 19, 7);
        lemma_find_is(tar_rs_path_then_size@, 10, 20, 32, 31);
        lemma_find_is(tar_rs_path_then_size@, 32, 20, 31, 22);
        lemma_find_is(tar_rs_path_then_size@, 61, 23, 31, 27);
        reveal_with_fuel(dec, 4);
        reveal_with_fuel(pax_from, 3);
    }
    let r_tar_rs_path_then_size = pax_size(&tar_rs_path_then_size);
    assert(r_tar_rs_path_then_size == Some(600u64));
}

// From the tar-rs test: the first size wins.
fn witness_tar_rs_first_size() {
    let tar_rs_first_size: [u8; 23] = [49, 50, 32, 115, 105, 122, 101, 61, 54, 48, 48, 10, 49, 49, 32, 115, 105, 122, 101, 61, 49, 48, 10];
    proof {
        lemma_find_is(tar_rs_first_size@, 10, 0, 23, 11);
        lemma_find_is(tar_rs_first_size@, 32, 0, 11, 2);
        lemma_find_is(tar_rs_first_size@, 61, 3, 11, 7);
        reveal_with_fuel(dec, 4);
        reveal_with_fuel(pax_from, 2);
    }
    let r_tar_rs_first_size = pax_size(&tar_rs_first_size);
    assert(r_tar_rs_first_size == Some(600u64));
}

// From the tar-rs test: no size, then padding.
fn witness_tar_rs_no_size() {
    let tar_rs_no_size: [u8; 31] = [50, 56, 32, 109, 116, 105, 109, 101, 61, 49, 55, 54, 56, 50, 52, 48, 49, 57, 53, 46, 55, 56, 57, 53, 53, 56, 53, 10, 0, 0, 0];
    proof {
        lemma_find_is(tar_rs_no_size@, 10, 0, 31, 27);
        lemma_find_is(tar_rs_no_size@, 32, 0, 27, 2);
        lemma_find_is(tar_rs_no_size@, 61, 3, 27, 8);
        lemma_find_is(tar_rs_no_size@, 10, 28, 31, 31);
        lemma_find_is(tar_rs_no_size@, 32, 28, 31, 31);
        reveal_with_fuel(dec, 4);
        reveal_with_fuel(pax_from, 3);
    }
    let r_tar_rs_no_size = pax_size(&tar_rs_no_size);
    assert(r_tar_rs_no_size is None);
}

// From the tar-rs test: a length longer than the line.
fn witness_tar_rs_long() {
    let tar_rs_long: [u8; 10] = [57, 57, 32, 115, 105, 122, 101, 61, 49, 10];
    proof {
        lemma_find_is(tar_rs_long@, 10, 0, 10, 9);
        lemma_find_is(tar_rs_long@, 32, 0, 9, 2);
        lemma_find_is(tar_rs_long@, 61, 3, 9, 7);
        reveal_with_fuel(dec, 4);
        reveal_with_fuel(pax_from, 2);
    }
    let r_tar_rs_long = pax_size(&tar_rs_long);
    assert(r_tar_rs_long is None);
}

// From the tar-rs test: the length counts a newline that is not there.
fn witness_tar_rs_unended() {
    let tar_rs_unended: [u8; 11] = [49, 49, 32, 115, 105, 122, 101, 61, 53, 49, 50];
    proof {
        lemma_find_is(tar_rs_unended@, 10, 0, 11, 11);
        lemma_find_is(tar_rs_unended@, 32, 0, 11, 2);
        lemma_find_is(tar_rs_unended@, 61, 3, 11, 7);
        reveal_with_fuel(dec, 4);
        reveal_with_fuel(pax_from, 2);
    }
    let r_tar_rs_unended = pax_size(&tar_rs_unended);
    assert(r_tar_rs_unended is None);
}

// From the tar-rs test: a newline inside a value breaks the line's length.
fn witness_tar_rs_newline_in_value() {
    let tar_rs_newline_in_value: [u8; 25] = [50, 52, 32, 99, 111, 109, 109, 101, 110, 116, 61, 97, 10, 49, 50, 32, 115, 105, 122, 101, 61, 53, 49, 50, 10];
    proof {
        lemma_find_is(tar_rs_newline_in_value@, 10, 0, 25, 12);
        lemma_find_is(tar_rs_newline_in_value@, 32, 0, 12, 2);
        lemma_find_is(tar_rs_newline_in_value@, 61, 3, 12, 10);
        lemma_find_is(tar_rs_newline_in_value@, 10, 13, 25, 24);
        lemma_find_is(tar_rs_newline_in_value@, 32, 13, 24, 15);
        lemma_find_is(tar_rs_newline_in_value@, 61, 16, 24, 20);
        reveal_with_fuel(dec, 4);
        reveal_with_fuel(pax_from, 3);
    }
    let r_tar_rs_newline_in_value = pax_size(&tar_rs_newline_in_value);
    assert(r_tar_rs_newline_in_value is None);
}

// From the tar-rs test: a record without '=' ends the search.
fn witness_tar_rs_no_eq() {
    let tar_rs_no_eq: [u8; 23] = [49, 49, 32, 102, 111, 111, 98, 97, 114, 33, 10, 49, 50, 32, 115, 105, 122, 101, 61, 53, 49, 50, 10];
    proof {
        lemma_find_is(tar_rs_no_eq@, 10, 0, 23, 10);
        lemma_find_is(tar_rs_no_eq@, 32, 0, 10, 2);
        lemma_find_is(tar_rs_no_eq@, 61, 3, 10, 10);
        reveal_with_fuel(dec, 4);
        reveal_with_fuel(pax_from, 2);
    }
    let r_tar_rs_no_eq = pax_size(&tar_rs_no_eq);
    assert(r_tar_rs_no_eq is None);
}

fn main() {
    witness_tar_rs_path_then_size();
    witness_tar_rs_first_size();
    witness_tar_rs_no_size();
    witness_tar_rs_long();
    witness_tar_rs_unended();
    witness_tar_rs_newline_in_value();
    witness_tar_rs_no_eq();
    witness_one();
    witness_second();
    witness_first_wins();
    witness_unended();
    witness_signed();
    witness_empty_value();
    witness_empty_line();
    witness_wrong_len();
    witness_no_eq();
    let empty: [u8; 0] = [];
    let none = pax_size(&empty);
    assert(none is None);
}

}
