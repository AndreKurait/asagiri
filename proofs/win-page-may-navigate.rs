use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/// The UTF-8 bytes of `uri` begin with `data:` (`str::starts_with("data:")`).
spec fn starts_with_data(bytes: Seq<u8>) -> bool {
    bytes.len() >= 5 && bytes[0] == 0x64u8 && bytes[1] == 0x61u8 && bytes[2] == 0x74u8 && bytes[3] == 0x61u8
        && bytes[4] == 0x3au8
}

/// The error page's addresses: empty, `about:blank`, or a `data:` address.
spec fn error_page_address(uri: Seq<char>) -> bool {
    uri.len() == 0 || uri == "about:blank"@ || starts_with_data(encode_utf8(uri))
}

/* EXECUTABLE_ITEMS */
fn may_navigate(uri: &str, page: &str, string_load: bool) -> (result: bool)
    ensures
        uri@ == page@ ==> result,
        !string_load ==> (result <==> uri@ == page@),
        string_load ==> (result <==> (uri@ == page@ || error_page_address(uri@))),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("data:text/html,<script>1</script>");
        is_ascii_chars_encode_utf8("data:text/html,<script>1</script>"@);
        reveal_strlit("data:");
        is_ascii_chars_encode_utf8("data:"@);
        reveal_strlit("data");
        is_ascii_chars_encode_utf8("data"@);
        reveal_strlit("Data:x");
        is_ascii_chars_encode_utf8("Data:x"@);
        reveal_strlit("https://example.com/");
        is_ascii_chars_encode_utf8("https://example.com/"@);
        reveal_strlit("");
    }
    let page = "https://asagiri.invalid/";
    let home = may_navigate(page, page, false);
    assert(home);
    let home_loading = may_navigate(page, page, true);
    assert(home_loading);
    let other = may_navigate("https://example.com/", page, false);
    assert(!other);
    let other_loading = may_navigate("https://example.com/", page, true);
    assert(!other_loading);
    let plain = may_navigate("http://asagiri.invalid/", page, false);
    assert(!plain);
    let sub = may_navigate("https://asagiri.invalid/x", page, false);
    assert(!sub);
    let file = may_navigate("file:///C:/Windows/win.ini", page, false);
    assert(!file);
    let script = may_navigate("javascript:1", page, false);
    assert(!script);
    let data = may_navigate("data:text/html,<script>1</script>", page, false);
    assert(!data);
    let data_loading = may_navigate("data:text/html,<script>1</script>", page, true);
    assert(data_loading);
    let bare_data = may_navigate("data:", page, true);
    assert(bare_data);
    let short = may_navigate("data", page, true);
    assert(!short);
    let upper = may_navigate("Data:x", page, true);
    assert(!upper);
    let blank = may_navigate("about:blank", page, false);
    assert(!blank);
    let blank_loading = may_navigate("about:blank", page, true);
    assert(blank_loading);
    let empty = may_navigate("", page, false);
    assert(!empty);
    let empty_loading = may_navigate("", page, true);
    assert(empty_loading);
}

}
