use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The four magic numbers, each as "the slice begins with these bytes".
spec fn gzip(h: Seq<u8>) -> bool {
    h.len() >= 2 && h[0] == 0x1f && h[1] == 0x8b
}

spec fn bzip2(h: Seq<u8>) -> bool {
    h.len() >= 3 && h[0] == 0x42 && h[1] == 0x5a && h[2] == 0x68
}

spec fn xz(h: Seq<u8>) -> bool {
    h.len() >= 6 && h[0] == 0xfd && h[1] == 0x37 && h[2] == 0x7a && h[3] == 0x58 && h[4] == 0x5a && h[5] == 0
}

spec fn zstd(h: Seq<u8>) -> bool {
    h.len() >= 4 && h[0] == 0x28 && h[1] == 0xb5 && h[2] == 0x2f && h[3] == 0xfd
}

fn upload_compression(head: &[u8]) -> (result: Upload)
    ensures
        gzip(head@) ==> result == Upload::Gzip,
        bzip2(head@) ==> result == Upload::Unsupported("bzip2"),
        xz(head@) ==> result == Upload::Unsupported("xz"),
        zstd(head@) ==> result == Upload::Zstd,
        !gzip(head@) && !bzip2(head@) && !xz(head@) && !zstd(head@) ==> result == Upload::Tar,
        head@.len() < 2 ==> result == Upload::Tar,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let gz: [u8; 6] = [0x1fu8, 0x8bu8, 8, 0, 0, 0];
    let r = upload_compression(&gz);
    assert(r == Upload::Gzip);
    let gz_short: [u8; 2] = [0x1fu8, 0x8bu8];
    let r = upload_compression(&gz_short);
    assert(r == Upload::Gzip);
    let half_gz: [u8; 1] = [0x1fu8];
    let r = upload_compression(&half_gz);
    assert(r == Upload::Tar);
    let bz: [u8; 6] = [b'B', b'Z', b'h', b'9', b'1', b'A'];
    let r = upload_compression(&bz);
    assert(r == Upload::Unsupported("bzip2"));
    let bz_short: [u8; 2] = [b'B', b'Z'];
    let r = upload_compression(&bz_short);
    assert(r == Upload::Tar);
    let x: [u8; 6] = [0xfdu8, b'7', b'z', b'X', b'Z', 0];
    let r = upload_compression(&x);
    assert(r == Upload::Unsupported("xz"));
    assert(r != Upload::Unsupported("bzip2"));
    let x_cut: [u8; 5] = [0xfdu8, b'7', b'z', b'X', b'Z'];
    let r = upload_compression(&x_cut);
    assert(r == Upload::Tar);
    let x_bad: [u8; 6] = [0xfdu8, b'7', b'z', b'X', b'Z', 1];
    let r = upload_compression(&x_bad);
    assert(r == Upload::Tar);
    let zs: [u8; 6] = [0x28u8, 0xb5u8, 0x2fu8, 0xfdu8, 0, 0];
    let r = upload_compression(&zs);
    assert(r == Upload::Zstd);
    let zs_cut: [u8; 3] = [0x28u8, 0xb5u8, 0x2fu8];
    let r = upload_compression(&zs_cut);
    assert(r == Upload::Tar);
    let tar: [u8; 6] = [b'e', b't', b'c', b'/', b'h', b'o'];
    let r = upload_compression(&tar);
    assert(r == Upload::Tar);
    let empty: [u8; 0] = [];
    let r = upload_compression(&empty);
    assert(r == Upload::Tar);
}

}
