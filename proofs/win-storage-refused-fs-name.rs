use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// A byte with ASCII uppercase letters lowercased, as `to_ascii_lowercase` does.
spec fn lower(b: u8) -> u8 {
    if 0x41u8 <= b && b <= 0x5au8 { (b + 32) as u8 } else { b }
}

/// `s` equals the lowercase `t`, ASCII case-insensitively.
spec fn same_name(s: Seq<u8>, t: Seq<u8>) -> bool {
    s.len() == t.len() && forall|i: int| 0 <= i < s.len() ==> lower(#[trigger] s[i]) == t[i]
}

spec fn fat() -> Seq<u8> { seq![0x66u8, 0x61u8, 0x74u8] }
spec fn fat32() -> Seq<u8> { seq![0x66u8, 0x61u8, 0x74u8, 0x33u8, 0x32u8] }
spec fn exfat() -> Seq<u8> { seq![0x65u8, 0x78u8, 0x66u8, 0x61u8, 0x74u8] }
spec fn msdos() -> Seq<u8> { seq![0x6du8, 0x73u8, 0x64u8, 0x6fu8, 0x73u8] }
spec fn vfat() -> Seq<u8> { seq![0x76u8, 0x66u8, 0x61u8, 0x74u8] }

/// One of the refused filesystems.
spec fn refused(s: Seq<u8>) -> bool {
    same_name(s, fat()) || same_name(s, fat32()) || same_name(s, exfat()) || same_name(s, msdos()) || same_name(s, vfat())
}

fn refused_fs_name(name: &[u8]) -> (result: bool)
    ensures
        result == refused(name@),
        name@.len() < 3 || name@.len() > 5 ==> !result,
        result ==> name@.len() == 3 || name@.len() == 4 || name@.len() == 5,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let upper: [u8; 5] = [b'F', b'A', b'T', b'3', b'2'];
    let r = refused_fs_name(&upper);
    assert(r) by { assert(same_name(upper@, fat32())); };
    let mixed: [u8; 5] = [b'e', b'x', b'F', b'A', b'T'];
    let r = refused_fs_name(&mixed);
    assert(r) by { assert(same_name(mixed@, exfat())); };
    let short: [u8; 3] = [b'F', b'a', b't'];
    let r = refused_fs_name(&short);
    assert(r) by { assert(same_name(short@, fat())); };
    let dos: [u8; 5] = [b'M', b'S', b'D', b'O', b'S'];
    let r = refused_fs_name(&dos);
    assert(r) by { assert(same_name(dos@, msdos())); };
    let v: [u8; 4] = [b'V', b'F', b'A', b'T'];
    let r = refused_fs_name(&v);
    assert(r) by { assert(same_name(v@, vfat())); };
    let ntfs: [u8; 4] = [b'N', b'T', b'F', b'S'];
    let r = refused_fs_name(&ntfs);
    assert(!r) by { assert(lower(ntfs@[0]) != vfat()[0]); };
    let refs: [u8; 4] = [b'R', b'e', b'F', b'S'];
    let r = refused_fs_name(&refs);
    assert(!r) by { assert(lower(refs@[0]) != vfat()[0]); };
    let fat64: [u8; 5] = [b'f', b'a', b't', b'6', b'4'];
    let r = refused_fs_name(&fat64);
    assert(!r) by {
        assert(lower(fat64@[3]) != fat32()[3]);
        assert(lower(fat64@[0]) != exfat()[0]);
        assert(lower(fat64@[0]) != msdos()[0]);
    };
    let fat12: [u8; 5] = [b'F', b'A', b'T', b'1', b'2'];
    let r = refused_fs_name(&fat12);
    assert(!r) by {
        assert(lower(fat12@[3]) != fat32()[3]);
        assert(lower(fat12@[0]) != exfat()[0]);
        assert(lower(fat12@[0]) != msdos()[0]);
    };
    let empty: [u8; 0] = [];
    let r = refused_fs_name(&empty);
    assert(!r);
    let long: [u8; 6] = [b'f', b'a', b't', b'3', b'2', b'x'];
    let r = refused_fs_name(&long);
    assert(!r);
    // `[` is one past `Z`: not a letter, not lowered to `{`.
    let fa: [u8; 3] = [b'F', b'A', b'['];
    let r = refused_fs_name(&fa);
    assert(!r) by { assert(lower(fa@[2]) != fat()[2]); };
}

}
