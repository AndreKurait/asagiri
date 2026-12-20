use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn kpkg_entry_budget(file_count: usize, total_bytes: u64, size: u64) -> (result: Result<(usize, u64, u64), KpkgLimit>)
    ensures
        file_count >= 500 ==> result == Err::<(usize, u64, u64), KpkgLimit>(KpkgLimit::Files),
        file_count < 500 && total_bytes + size > 67108864 ==> result == Err::<(usize, u64, u64), KpkgLimit>(KpkgLimit::Bytes),
        file_count < 500 && total_bytes + size <= 67108864 ==> result == Ok::<(usize, u64, u64), KpkgLimit>((
            (file_count + 1) as usize,
            (total_bytes + size) as u64,
            (67108864 - total_bytes + 1) as u64,
        )),
        match result {
            Ok((files, total, read_limit)) => files <= 500 && total <= 67108864 && total == total_bytes + size
                && read_limit == 67108864 - total + size + 1 && read_limit > size,
            Err(_) => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let first = kpkg_entry_budget(0, 0, 0);
    assert(first == Ok::<(usize, u64, u64), KpkgLimit>((1usize, 0u64, 67108865u64)));
    let last_file = kpkg_entry_budget(499, 10, 5);
    assert(last_file == Ok::<(usize, u64, u64), KpkgLimit>((500usize, 15u64, 67108855u64)));
    let too_many = kpkg_entry_budget(500, 0, 0);
    assert(too_many == Err::<(usize, u64, u64), KpkgLimit>(KpkgLimit::Files));
    let count_first = kpkg_entry_budget(usize::MAX, u64::MAX, u64::MAX);
    assert(count_first == Err::<(usize, u64, u64), KpkgLimit>(KpkgLimit::Files));
    let exactly_full = kpkg_entry_budget(3, 67108863, 1);
    assert(exactly_full == Ok::<(usize, u64, u64), KpkgLimit>((4usize, 67108864u64, 2u64)));
    let one_over = kpkg_entry_budget(3, 67108864, 1);
    assert(one_over == Err::<(usize, u64, u64), KpkgLimit>(KpkgLimit::Bytes));
    let whole = kpkg_entry_budget(0, 0, 67108864);
    assert(whole == Ok::<(usize, u64, u64), KpkgLimit>((1usize, 67108864u64, 67108865u64)));
    let huge = kpkg_entry_budget(0, 1, u64::MAX);
    assert(huge == Err::<(usize, u64, u64), KpkgLimit>(KpkgLimit::Bytes));
}

}
