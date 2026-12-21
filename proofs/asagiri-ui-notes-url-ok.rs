use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/// The 48 bytes every page What's new opens begins with.
spec fn releases() -> Seq<u8> {
    encode_utf8("https://github.com/AndreKurait/asagiri/releases/"@)
}

/// A byte the rest of the address may hold: an ASCII letter or digit, or one of `-._~/#`.
spec fn allowed(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'z') || (b'A' <= b <= b'Z')
        || b == b'-' || b == b'.' || b == b'_' || b == b'~' || b == b'/' || b == b'#'
}

/// `strip_prefix(releases)` succeeds, and the rest holds only allowed bytes and no `..`.
spec fn notes_ok(u: Seq<u8>) -> bool {
    &&& u.len() >= releases().len()
    &&& u.subrange(0, releases().len() as int) == releases()
    &&& forall|i: int| releases().len() <= i < u.len() ==> allowed(#[trigger] u[i])
    &&& forall|i: int| releases().len() <= i && i + 1 < u.len() ==> !(#[trigger] u[i] == b'.' && u[i + 1] == b'.')
}

fn notes_url_ok(url: &str) -> (result: bool)
    ensures
        result == notes_ok(encode_utf8(url@)),
        result ==> encode_utf8(url@).subrange(0, releases().len() as int) == releases(),
        result ==> forall|i: int| 0 <= i < encode_utf8(url@).len() ==> #[trigger] encode_utf8(url@)[i] < 0x80,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("https://github.com/AndreKurait/asagiri/releases/");
        is_ascii_chars_encode_utf8("https://github.com/AndreKurait/asagiri/releases/"@);
        assert(releases().len() == 48);
        assert(releases()[38] == b'/' && releases()[47] == b'/');
        reveal_strlit("https://github.com/AndreKurait/asagiri/releases/tag/v0.1.18");
        is_ascii_chars_encode_utf8("https://github.com/AndreKurait/asagiri/releases/tag/v0.1.18"@);
        assert(encode_utf8("https://github.com/AndreKurait/asagiri/releases/tag/v0.1.18"@).subrange(0, 48) =~= releases());
        reveal_strlit("https://github.com/AndreKurait/asagiri/releases/");
        is_ascii_chars_encode_utf8("https://github.com/AndreKurait/asagiri/releases/"@);
        assert(encode_utf8("https://github.com/AndreKurait/asagiri/releases/"@).subrange(0, 48) =~= releases());
        reveal_strlit("https://github.com/other/repo");
        is_ascii_chars_encode_utf8("https://github.com/other/repo"@);
        reveal_strlit("https://github.com/AndreKurait/asagiri/issues/1");
        is_ascii_chars_encode_utf8("https://github.com/AndreKurait/asagiri/issues/1"@);
        reveal_strlit("https://github.com/AndreKurait/asagiri-other/releases/x");
        is_ascii_chars_encode_utf8("https://github.com/AndreKurait/asagiri-other/releases/x"@);
        assert(encode_utf8("https://github.com/AndreKurait/asagiri-other/releases/x"@).subrange(0, 48)[38] != releases()[38]);
        reveal_strlit("https://github.com/AndreKurait/asagiri/releases/../../../other/repo");
        is_ascii_chars_encode_utf8("https://github.com/AndreKurait/asagiri/releases/../../../other/repo"@);
        assert(encode_utf8("https://github.com/AndreKurait/asagiri/releases/../../../other/repo"@)[48] == b'.' && encode_utf8("https://github.com/AndreKurait/asagiri/releases/../../../other/repo"@)[49] == b'.');
        reveal_strlit("https://github.com.evil.example/AndreKurait/asagiri/releases/");
        is_ascii_chars_encode_utf8("https://github.com.evil.example/AndreKurait/asagiri/releases/"@);
        assert(encode_utf8("https://github.com.evil.example/AndreKurait/asagiri/releases/"@).subrange(0, 48)[18] != releases()[18]);
        reveal_strlit("http://github.com/AndreKurait/asagiri/releases/x");
        is_ascii_chars_encode_utf8("http://github.com/AndreKurait/asagiri/releases/x"@);
        assert(encode_utf8("http://github.com/AndreKurait/asagiri/releases/x"@).subrange(0, 48)[4] != releases()[4]);
        reveal_strlit("https://github.com/AndreKurait/asagiri/releases/x?y");
        is_ascii_chars_encode_utf8("https://github.com/AndreKurait/asagiri/releases/x?y"@);
        assert(!allowed(encode_utf8("https://github.com/AndreKurait/asagiri/releases/x?y"@)[49]));
        reveal_strlit("https://github.com/AndreKurait/asagiri/releases/@x");
        is_ascii_chars_encode_utf8("https://github.com/AndreKurait/asagiri/releases/@x"@);
        assert(!allowed(encode_utf8("https://github.com/AndreKurait/asagiri/releases/@x"@)[48]));
        reveal_strlit("https://runkiri.com/blog/asagiri-0-3-0/");
        is_ascii_chars_encode_utf8("https://runkiri.com/blog/asagiri-0-3-0/"@);
        reveal_strlit("https://github.com/libracoder/kiri/releases/tag/v0.3.0");
        is_ascii_chars_encode_utf8("https://github.com/libracoder/kiri/releases/tag/v0.3.0"@);
        assert(encode_utf8("https://github.com/libracoder/kiri/releases/tag/v0.3.0"@).subrange(0, 48)[19] != releases()[19]);
        reveal_strlit("https://github.com/libracoder/kiri-forge");
        is_ascii_chars_encode_utf8("https://github.com/libracoder/kiri-forge"@);
        reveal_strlit("https://github.com/AndreKurait/asagiri/releases");
        is_ascii_chars_encode_utf8("https://github.com/AndreKurait/asagiri/releases"@);
    }
    let ok = notes_url_ok("https://github.com/AndreKurait/asagiri/releases/tag/v0.1.18");
    assert(ok);
    let ok = notes_url_ok("https://github.com/AndreKurait/asagiri/releases/");
    assert(ok);
    let refused = notes_url_ok("https://github.com/other/repo");
    assert(!refused);
    let refused = notes_url_ok("https://github.com/AndreKurait/asagiri/issues/1");
    assert(!refused);
    let refused = notes_url_ok("https://github.com/AndreKurait/asagiri-other/releases/x");
    assert(!refused);
    let refused = notes_url_ok("https://github.com/AndreKurait/asagiri/releases/../../../other/repo");
    assert(!refused);
    let refused = notes_url_ok("https://github.com.evil.example/AndreKurait/asagiri/releases/");
    assert(!refused);
    let refused = notes_url_ok("http://github.com/AndreKurait/asagiri/releases/x");
    assert(!refused);
    let refused = notes_url_ok("https://github.com/AndreKurait/asagiri/releases/x?y");
    assert(!refused);
    let refused = notes_url_ok("https://github.com/AndreKurait/asagiri/releases/@x");
    assert(!refused);
    let refused = notes_url_ok("https://runkiri.com/blog/asagiri-0-3-0/");
    assert(!refused);
    let refused = notes_url_ok("https://github.com/libracoder/kiri/releases/tag/v0.3.0");
    assert(!refused);
    let refused = notes_url_ok("https://github.com/libracoder/kiri-forge");
    assert(!refused);
    let refused = notes_url_ok("https://github.com/AndreKurait/asagiri/releases");
    assert(!refused);
}

}
