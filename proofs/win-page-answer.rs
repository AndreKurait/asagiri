use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/// ASCII lowercase of one byte, as `u8::to_ascii_lowercase`.
spec fn lower(b: u8) -> u8 {
    if 65 <= b && b <= 90 { (b + 32) as u8 } else { b }
}

/// `bytes` equals `GET` ignoring ASCII case (`eq_ignore_ascii_case`).
spec fn is_get(bytes: Seq<u8>) -> bool {
    bytes.len() == 3 && lower(bytes[0]) == 0x67u8 && lower(bytes[1]) == 0x65u8 && lower(bytes[2]) == 0x74u8
}

/* EXECUTABLE_ITEMS */

fn answer(method: &str, uri: &str) -> (result: Answer)
    ensures
        result == Answer::Page <==> (is_get(encode_utf8(method@)) && uri@ == "https://asagiri.invalid/"@),
        result == Answer::NotFound <==> !(is_get(encode_utf8(method@)) && uri@ == "https://asagiri.invalid/"@),
        PAGE_URL@ == "https://asagiri.invalid/"@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("GET");
        is_ascii_chars_encode_utf8("GET"@);
        reveal_strlit("get");
        is_ascii_chars_encode_utf8("get"@);
        reveal_strlit("gEt");
        is_ascii_chars_encode_utf8("gEt"@);
        reveal_strlit("POST");
        is_ascii_chars_encode_utf8("POST"@);
        reveal_strlit("GETS");
        is_ascii_chars_encode_utf8("GETS"@);
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
    }
    let page = answer("GET", PAGE_URL);
    assert(page == Answer::Page);
    let lower_case = answer("get", "https://asagiri.invalid/");
    assert(lower_case == Answer::Page);
    let mixed = answer("gEt", PAGE_URL);
    assert(mixed == Answer::Page);
    let post = answer("POST", PAGE_URL);
    assert(post == Answer::NotFound);
    let gets = answer("GETS", PAGE_URL);
    assert(gets == Answer::NotFound);
    let empty = answer("", PAGE_URL);
    assert(empty == Answer::NotFound);
    let other_path = answer("GET", "https://asagiri.invalid/index.html");
    assert(other_path == Answer::NotFound);
    let query = answer("GET", "https://asagiri.invalid/?x=1");
    assert(query == Answer::NotFound);
    let plain = answer("GET", "http://asagiri.invalid/");
    assert(plain == Answer::NotFound);
    let lookalike = answer("GET", "https://asagiri.invalid.example/");
    assert(lookalike == Answer::NotFound);
    let no_slash = answer("GET", "https://asagiri.invalid");
    assert(no_slash == Answer::NotFound);
}

}
