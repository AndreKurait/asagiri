use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `s` ends with the bytes of `suffix`.
spec fn ends_with(s: Seq<u8>, suffix: Seq<u8>) -> bool {
    s.len() >= suffix.len()
        && forall|i: int| 0 <= i < suffix.len() ==> s[s.len() - suffix.len() + i] == #[trigger] suffix[i]
}

spec fn plus_gzip() -> Seq<u8> { seq![43u8, 103u8, 122u8, 105u8, 112u8] }
spec fn dot_gzip() -> Seq<u8> { seq![46u8, 103u8, 122u8, 105u8, 112u8] }
spec fn plus_zstd() -> Seq<u8> { seq![43u8, 122u8, 115u8, 116u8, 100u8] }
spec fn dot_zstd() -> Seq<u8> { seq![46u8, 122u8, 115u8, 116u8, 100u8] }
spec fn dot_tar() -> Seq<u8> { seq![46u8, 116u8, 97u8, 114u8] }

spec fn declared(s: Seq<u8>) -> Option<DeclaredFormat> {
    if ends_with(s, plus_gzip()) || ends_with(s, dot_gzip()) {
        Some(DeclaredFormat::Gzip)
    } else if ends_with(s, plus_zstd()) || ends_with(s, dot_zstd()) {
        Some(DeclaredFormat::Zstd)
    } else if ends_with(s, dot_tar()) {
        Some(DeclaredFormat::Tar)
    } else {
        None
    }
}

fn declared_format(media_type: &[u8]) -> (result: Option<DeclaredFormat>)
    ensures
        result == declared(media_type@),
        result == Some(DeclaredFormat::Gzip) <==> (ends_with(media_type@, plus_gzip()) || ends_with(media_type@, dot_gzip())),
        result == Some(DeclaredFormat::Tar) ==> !ends_with(media_type@, plus_gzip()) && !ends_with(media_type@, plus_zstd()),
        result == None::<DeclaredFormat> ==> !ends_with(media_type@, dot_tar()),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "x.tar+gzip"
    let tar_gzip: [u8; 10] = [120, 46, 116, 97, 114, 43, 103, 122, 105, 112];
    let r = declared_format(&tar_gzip);
    assert(tar_gzip@.subrange(5, 10) == plus_gzip());
    assert(r == Some(DeclaredFormat::Gzip));
    // ".gzip"
    let gzip: [u8; 5] = [46, 103, 122, 105, 112];
    let r = declared_format(&gzip);
    assert(gzip@.subrange(0, 5) == dot_gzip());
    assert(r == Some(DeclaredFormat::Gzip));
    // "v1.tar+zstd"
    let zstd: [u8; 11] = [118, 49, 46, 116, 97, 114, 43, 122, 115, 116, 100];
    let r = declared_format(&zstd);
    assert(zstd@.subrange(6, 11) == plus_zstd());
    assert(r == Some(DeclaredFormat::Zstd));
    // "x.zstd"
    let dzstd: [u8; 6] = [120, 46, 122, 115, 116, 100];
    let r = declared_format(&dzstd);
    assert(dzstd@.subrange(1, 6) == dot_zstd());
    assert(r == Some(DeclaredFormat::Zstd));
    // ".tar", exactly four bytes
    let tar: [u8; 4] = [46, 116, 97, 114];
    let r = declared_format(&tar);
    assert(tar@.subrange(0, 4) == dot_tar());
    assert(r == Some(DeclaredFormat::Tar));
    // "tar", "gzip" (no separator), "" and ".tar+json"
    let short: [u8; 3] = [116, 97, 114];
    let r = declared_format(&short);
    assert(r == None::<DeclaredFormat>);
    let bare: [u8; 5] = [120, 103, 122, 105, 112];
    let r = declared_format(&bare);
    assert(bare@.subrange(1, 5) != dot_tar());
    assert(bare@[0] != 43u8 && bare@[0] != 46u8);
    assert(r == None::<DeclaredFormat>);
    let empty: [u8; 0] = [];
    let r = declared_format(&empty);
    assert(r == None::<DeclaredFormat>);
}

}
