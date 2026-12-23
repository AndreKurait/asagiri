use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The number of the last page of a `len`-byte file in `page`-byte pages,
/// 0 for a file under two pages, at most u32::MAX.
spec fn last_page_number(len: u64, page: usize) -> int {
    let n = len as int / page as int;
    if n == 0 { 0 } else if n - 1 > 0xffff_ffff { 0xffff_ffff } else { n - 1 }
}

/// The ten bytes "SWAPSPACE2".
spec fn magic() -> Seq<u8> {
    seq![0x53u8, 0x57u8, 0x41u8, 0x50u8, 0x53u8, 0x50u8, 0x41u8, 0x43u8, 0x45u8, 0x32u8]
}

fn header(len: u64, page: usize) -> (result: Vec<u8>)
    requires
        1042 <= page,
    ensures
        result@.len() == page,
        result@[1024] == 1 && result@[1025] == 0 && result@[1026] == 0 && result@[1027] == 0,
        result@[1028] as int == last_page_number(len, page) % 256,
        result@[1029] as int == (last_page_number(len, page) / 256) % 256,
        result@[1030] as int == (last_page_number(len, page) / 65536) % 256,
        result@[1031] as int == last_page_number(len, page) / 16777216,
        forall|i: int| 0 <= i < 1024 ==> #[trigger] result@[i] == 0,
        forall|i: int| 1032 <= i < page - 10 ==> #[trigger] result@[i] == 0,
        forall|k: int| 0 <= k < 10 ==> #[trigger] result@[page - 10 + k] == magic()[k],
{
/* EXECUTABLE_BODY */
}

fn main() {
    // The test's inputs: 1 GiB in 4 KiB pages and in 16 KiB pages.
    let h = header(1073741824, 4096);
    assert(h@.len() == 4096);
    assert(last_page_number(1073741824, 4096) == 262143);
    assert(h@[1024] == 1 && h@[1025] == 0 && h@[1026] == 0 && h@[1027] == 0);
    assert(h@[1028] == 0xff && h@[1029] == 0xff && h@[1030] == 0x03 && h@[1031] == 0);
    assert(h@[1032] == 0 && h@[1033] == 0 && h@[1034] == 0 && h@[1035] == 0);
    assert(h@[4096 - 10 + 0] == magic()[0] && h@[4096 - 10 + 9] == magic()[9]);
    assert(h@[4086] == 0x53 && h@[4095] == 0x32);
    let h = header(1073741824, 16384);
    assert(h@.len() == 16384);
    assert(last_page_number(1073741824, 16384) == 65535);
    assert(h@[1028] == 0xff && h@[1029] == 0xff && h@[1030] == 0 && h@[1031] == 0);
    assert(h@[16384 - 10 + 0] == magic()[0] && h@[16384 - 10 + 9] == magic()[9]);
    assert(h@[16374] == 0x53 && h@[16383] == 0x32);
    // Under two pages: last page 0.
    let h = header(4096, 4096);
    assert(h@[1028] == 0 && h@[1029] == 0 && h@[1030] == 0 && h@[1031] == 0);
    let h = header(0, 65536);
    assert(h@.len() == 65536);
    assert(h@[1028] == 0 && h@[1031] == 0);
    // Past u32::MAX pages: the count saturates.
    let h = header(u64::MAX, 1042);
    assert(last_page_number(u64::MAX, 1042) == 0xffff_ffff);
    assert(h@[1028] == 0xff && h@[1029] == 0xff && h@[1030] == 0xff && h@[1031] == 0xff);
    // The smallest page the contract takes: the magic right after the count.
    assert(h@[1042 - 10 + 0] == magic()[0] && h@[1042 - 10 + 9] == magic()[9]);
    assert(h@.len() == 1042 && h@[1032] == 0x53 && h@[1041] == 0x32);
}

}
