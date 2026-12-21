use vstd::prelude::*;
use vstd::utf8::*;

verus! {

spec fn starts_https(s: Seq<u8>) -> bool {
    s.len() >= 8 && s[0] == b'h' && s[1] == b't' && s[2] == b't' && s[3] == b'p' && s[4] == b's'
        && s[5] == b':' && s[6] == b'/' && s[7] == b'/'
}

spec fn starts_http(s: Seq<u8>) -> bool {
    s.len() >= 7 && s[0] == b'h' && s[1] == b't' && s[2] == b't' && s[3] == b'p' && s[4] == b':'
        && s[5] == b'/' && s[6] == b'/'
}

// Where the address after the scheme begins; 0 when there is no http(s) scheme.
spec fn address_start(s: Seq<u8>) -> int {
    if starts_https(s) { 8 } else if starts_http(s) { 7 } else { 0 }
}

// The first byte of the address: an ASCII letter, digit or '['.
spec fn address_first(b: u8) -> bool {
    (b'a' <= b && b <= b'z') || (b'A' <= b && b <= b'Z') || (b'0' <= b && b <= b'9') || b == b'['
}

// Visible ASCII: '!' through '~'.
spec fn all_visible(s: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < s.len() ==> 0x21 <= #[trigger] s[i] <= 0x7e
}

spec fn openable(s: Seq<u8>) -> bool {
    address_start(s) > 0 && address_start(s) < s.len() && address_first(s[address_start(s)])
        && s.len() <= 2048 && all_visible(s)
}

fn web_link(url: &str) -> (result: bool)
    ensures
        result == openable(encode_utf8(url@)),
        result ==> encode_utf8(url@).len() <= 2048,
        result ==> all_visible(encode_utf8(url@)),
        result ==> starts_https(encode_utf8(url@)) || starts_http(encode_utf8(url@)),
        result ==> address_first(encode_utf8(url@)[address_start(encode_utf8(url@))]),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("https://example.com");
        is_ascii_chars_encode_utf8("https://example.com"@);
    }
    let ok = web_link("https://example.com");
    assert(ok);
    proof {
        reveal_strlit("http://Example.com/x");
        is_ascii_chars_encode_utf8("http://Example.com/x"@);
    }
    let ok = web_link("http://Example.com/x");
    assert(ok);
    proof {
        reveal_strlit("https:///x");
        is_ascii_chars_encode_utf8("https:///x"@);
    }
    let refused = web_link("https:///x");
    assert(!refused);
    proof {
        reveal_strlit("http://:80");
        is_ascii_chars_encode_utf8("http://:80"@);
    }
    let refused = web_link("http://:80");
    assert(!refused);
}

fn witnesses_1() {
    proof {
        reveal_strlit("http://9.9.9.9:80/");
        is_ascii_chars_encode_utf8("http://9.9.9.9:80/"@);
    }
    let ok = web_link("http://9.9.9.9:80/");
    assert(ok);
    proof {
        reveal_strlit("https://[::1]:8080/");
        is_ascii_chars_encode_utf8("https://[::1]:8080/"@);
    }
    let ok = web_link("https://[::1]:8080/");
    assert(ok);
    proof {
        reveal_strlit("http://localhost");
        is_ascii_chars_encode_utf8("http://localhost"@);
    }
    let ok = web_link("http://localhost");
    assert(ok);
    proof {
        reveal_strlit("http://h:1");
        is_ascii_chars_encode_utf8("http://h:1"@);
    }
    let ok = web_link("http://h:1");
    assert(ok);
    proof {
        reveal_strlit("https://a");
        is_ascii_chars_encode_utf8("https://a"@);
    }
    let ok = web_link("https://a");
    assert(ok);
}

fn witnesses_2() {
    proof {
        reveal_strlit("http://[::1]");
        is_ascii_chars_encode_utf8("http://[::1]"@);
    }
    let ok = web_link("http://[::1]");
    assert(ok);
    proof {
        reveal_strlit("https://9");
        is_ascii_chars_encode_utf8("https://9"@);
    }
    let ok = web_link("https://9");
    assert(ok);
    proof {
        reveal_strlit("http://Z");
        is_ascii_chars_encode_utf8("http://Z"@);
    }
    let ok = web_link("http://Z");
    assert(ok);
    proof {
        reveal_strlit("http://z");
        is_ascii_chars_encode_utf8("http://z"@);
    }
    let ok = web_link("http://z");
    assert(ok);
    proof {
        reveal_strlit("https://.example.com");
        is_ascii_chars_encode_utf8("https://.example.com"@);
    }
    let refused = web_link("https://.example.com");
    assert(!refused);
}

fn witnesses_3() {
    proof {
        reveal_strlit("http://-x");
        is_ascii_chars_encode_utf8("http://-x"@);
    }
    let refused = web_link("http://-x");
    assert(!refused);
    proof {
        reveal_strlit("https://@evil");
        is_ascii_chars_encode_utf8("https://@evil"@);
    }
    let refused = web_link("https://@evil");
    assert(!refused);
    proof {
        reveal_strlit("http://%2e");
        is_ascii_chars_encode_utf8("http://%2e"@);
    }
    let refused = web_link("http://%2e");
    assert(!refused);
    proof {
        reveal_strlit("https://?q");
        is_ascii_chars_encode_utf8("https://?q"@);
    }
    let refused = web_link("https://?q");
    assert(!refused);
    proof {
        reveal_strlit("http://#x");
        is_ascii_chars_encode_utf8("http://#x"@);
    }
    let refused = web_link("http://#x");
    assert(!refused);
}

fn witnesses_4() {
    proof {
        reveal_strlit("https://\\host");
        is_ascii_chars_encode_utf8("https://\\host"@);
    }
    let refused = web_link("https://\\host");
    assert(!refused);
    proof {
        reveal_strlit("http://_x");
        is_ascii_chars_encode_utf8("http://_x"@);
    }
    let refused = web_link("http://_x");
    assert(!refused);
    proof {
        reveal_strlit("https://]");
        is_ascii_chars_encode_utf8("https://]"@);
    }
    let refused = web_link("https://]");
    assert(!refused);
    proof {
        reveal_strlit("http://~x");
        is_ascii_chars_encode_utf8("http://~x"@);
    }
    let refused = web_link("http://~x");
    assert(!refused);
    proof {
        reveal_strlit("https://");
        is_ascii_chars_encode_utf8("https://"@);
    }
    let refused = web_link("https://");
    assert(!refused);
}

fn witnesses_5() {
    proof {
        reveal_strlit("http://");
        is_ascii_chars_encode_utf8("http://"@);
    }
    let refused = web_link("http://");
    assert(!refused);
    proof {
        reveal_strlit("http:///x");
        is_ascii_chars_encode_utf8("http:///x"@);
    }
    let refused = web_link("http:///x");
    assert(!refused);
    proof {
        reveal_strlit("https:///");
        is_ascii_chars_encode_utf8("https:///"@);
    }
    let refused = web_link("https:///");
    assert(!refused);
    proof {
        reveal_strlit("https://a b");
        is_ascii_chars_encode_utf8("https://a b"@);
        assert(encode_utf8("https://a b"@)[9] == 0x20);
    }
    let refused = web_link("https://a b");
    assert(!refused);
    proof {
        reveal_strlit("https://a\x7f");
        is_ascii_chars_encode_utf8("https://a\x7f"@);
        assert(encode_utf8("https://a\x7f"@)[9] == 0x7f);
    }
    let refused = web_link("https://a\x7f");
    assert(!refused);
}

fn witnesses_6() {
    proof {
        reveal_strlit("https://\0");
        is_ascii_chars_encode_utf8("https://\0"@);
    }
    let refused = web_link("https://\0");
    assert(!refused);
    proof {
        reveal_strlit("HTTPS://x");
        is_ascii_chars_encode_utf8("HTTPS://x"@);
    }
    let refused = web_link("HTTPS://x");
    assert(!refused);
    proof {
        reveal_strlit("httpx://x");
        is_ascii_chars_encode_utf8("httpx://x"@);
    }
    let refused = web_link("httpx://x");
    assert(!refused);
    proof {
        reveal_strlit("file:///x");
        is_ascii_chars_encode_utf8("file:///x"@);
    }
    let refused = web_link("file:///x");
    assert(!refused);
    proof {
        reveal_strlit("ssh://h");
        is_ascii_chars_encode_utf8("ssh://h"@);
    }
    let refused = web_link("ssh://h");
    assert(!refused);
}

fn witnesses_7() {
    proof {
        reveal_strlit("https://:1");
        is_ascii_chars_encode_utf8("https://:1"@);
    }
    let refused = web_link("https://:1");
    assert(!refused);
    proof {
        reveal_strlit("http://.x");
        is_ascii_chars_encode_utf8("http://.x"@);
    }
    let refused = web_link("http://.x");
    assert(!refused);
    proof {
        reveal_strlit("http://@x");
        is_ascii_chars_encode_utf8("http://@x"@);
    }
    let refused = web_link("http://@x");
    assert(!refused);
    proof {
        reveal_strlit("http://]");
        is_ascii_chars_encode_utf8("http://]"@);
    }
    let refused = web_link("http://]");
    assert(!refused);
    proof {
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
    }
    let refused = web_link("");
    assert(!refused);
}

}
