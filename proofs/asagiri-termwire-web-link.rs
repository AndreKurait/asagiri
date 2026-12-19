use vstd::prelude::*;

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

fn web_link_bytes(url: &[u8]) -> (result: bool)
    ensures
        result == openable(url@),
        result ==> url@.len() <= 2048,
        result ==> all_visible(url@),
        result ==> starts_https(url@) || starts_http(url@),
        result ==> address_first(url@[address_start(url@)]),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let good0: [u8; 10] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'h', b':', b'1'];
    assert forall|i: int| 0 <= i < 10 implies 0x21 <= #[trigger] good0@[i] <= 0x7e by {
        assert(0 <= i < 10);
    }
    let ok = web_link_bytes(&good0);
    assert(ok);
    let good1: [u8; 9] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'a'];
    assert forall|i: int| 0 <= i < 9 implies 0x21 <= #[trigger] good1@[i] <= 0x7e by {
        assert(0 <= i < 9);
    }
    let ok = web_link_bytes(&good1);
    assert(ok);
    let bad0: [u8; 8] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/'];
    let refused = web_link_bytes(&bad0);
    assert(!refused);
    let bad1: [u8; 7] = [b'h', b't', b't', b'p', b':', b'/', b'/'];
    let refused = web_link_bytes(&bad1);
    assert(!refused);
    let bad2: [u8; 9] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'/', b'x'];
    let refused = web_link_bytes(&bad2);
    assert(!refused);
    let bad3: [u8; 9] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'/'];
    let refused = web_link_bytes(&bad3);
    assert(!refused);
    let bad4: [u8; 11] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'a', b' ', b'b'];
    let refused = web_link_bytes(&bad4);
    assert(!refused);
    let bad5: [u8; 10] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'a', 0x7fu8];
    let refused = web_link_bytes(&bad5);
    assert(!refused);
    let bad6: [u8; 9] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', 0x00u8];
    let refused = web_link_bytes(&bad6);
    assert(!refused);
    let bad7: [u8; 9] = [b'H', b'T', b'T', b'P', b'S', b':', b'/', b'/', b'x'];
    let refused = web_link_bytes(&bad7);
    assert(!refused);
    let bad8: [u8; 9] = [b'h', b't', b't', b'p', b'x', b':', b'/', b'/', b'x'];
    let refused = web_link_bytes(&bad8);
    assert(!refused);
    let bad9: [u8; 9] = [b'f', b'i', b'l', b'e', b':', b'/', b'/', b'/', b'x'];
    let refused = web_link_bytes(&bad9);
    assert(!refused);
    let bad10: [u8; 7] = [b's', b's', b'h', b':', b'/', b'/', b'h'];
    let refused = web_link_bytes(&bad10);
    assert(!refused);
    let v6: [u8; 12] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'[', b':', b':', b'1', b']'];
    assert forall|i: int| 0 <= i < 12 implies 0x21 <= #[trigger] v6@[i] <= 0x7e by {
        assert(0 <= i < 12);
    }
    let ok = web_link_bytes(&v6);
    assert(ok);
    let digit: [u8; 9] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'9'];
    assert forall|i: int| 0 <= i < 9 implies 0x21 <= #[trigger] digit@[i] <= 0x7e by {
        assert(0 <= i < 9);
    }
    let ok = web_link_bytes(&digit);
    assert(ok);
    let upper: [u8; 8] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'Z'];
    assert forall|i: int| 0 <= i < 8 implies 0x21 <= #[trigger] upper@[i] <= 0x7e by {
        assert(0 <= i < 8);
    }
    let ok = web_link_bytes(&upper);
    assert(ok);
    let lower_z: [u8; 8] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'z'];
    assert forall|i: int| 0 <= i < 8 implies 0x21 <= #[trigger] lower_z@[i] <= 0x7e by {
        assert(0 <= i < 8);
    }
    let ok = web_link_bytes(&lower_z);
    assert(ok);
    let colon: [u8; 10] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b':', b'1'];
    let refused = web_link_bytes(&colon);
    assert(!refused);
    let dot: [u8; 9] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'.', b'x'];
    let refused = web_link_bytes(&dot);
    assert(!refused);
    let at: [u8; 9] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'@', b'x'];
    let refused = web_link_bytes(&at);
    assert(!refused);
    let close: [u8; 8] = [b'h', b't', b't', b'p', b':', b'/', b'/', b']'];
    let refused = web_link_bytes(&close);
    assert(!refused);
    let empty: [u8; 0] = [];
    let refused = web_link_bytes(&empty);
    assert(!refused);
}

}
