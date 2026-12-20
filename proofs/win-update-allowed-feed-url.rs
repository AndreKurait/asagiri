use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Visible ASCII, '!' to '~'.
spec fn graphic(b: u8) -> bool {
    0x21 <= b <= 0x7e
}

spec fn file_scheme(s: Seq<u8>) -> bool {
    s.len() >= 8 && s[0] == b'f' && s[1] == b'i' && s[2] == b'l' && s[3] == b'e' && s[4] == b':' && s[5] == b'/'
        && s[6] == b'/' && s[7] == b'/'
}

spec fn https_scheme(s: Seq<u8>) -> bool {
    s.len() >= 8 && s[0] == b'h' && s[1] == b't' && s[2] == b't' && s[3] == b'p' && s[4] == b's' && s[5] == b':'
        && s[6] == b'/' && s[7] == b'/'
}

// What ends an authority.
spec fn delimiter(b: u8) -> bool {
    b == b'/' || b == b'?' || b == b'#'
}

// The index of the first '/', '?' or '#' at or after `i`, or the length when there is none.
spec fn authority_end(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if i < 0 || i >= s.len() {
        s.len() as int
    } else if delimiter(s[i]) {
        i
    } else {
        authority_end(s, i + 1)
    }
}

// The verdict on a feed URL, check by check in production's order.
spec fn verdict(s: Seq<u8>, debug: bool) -> FeedUrl {
    if s.len() == 0 || exists|i: int| 0 <= i < s.len() && !graphic(#[trigger] s[i]) {
        FeedUrl::Invalid
    } else if debug && file_scheme(s) {
        FeedUrl::Allowed
    } else if !https_scheme(s) {
        FeedUrl::NotHttps
    } else if exists|i: int| 8 <= i < s.len() && #[trigger] s[i] == b'\\' {
        FeedUrl::Backslash
    } else if authority_end(s, 8) == 8 || exists|i: int| 8 <= i < authority_end(s, 8) && #[trigger] s[i] == b'@' {
        FeedUrl::BadAuthority
    } else {
        FeedUrl::Allowed
    }
}

proof fn end_facts(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
    ensures
        i <= authority_end(s, i) <= s.len(),
        forall|j: int| i <= j < authority_end(s, i) ==> !delimiter(#[trigger] s[j]),
        authority_end(s, i) < s.len() ==> delimiter(s[authority_end(s, i)]),
    decreases s.len() - i,
{
    if i < s.len() && !delimiter(s[i]) {
        end_facts(s, i + 1);
    }
}

fn check_feed_url(url: &[u8], debug: bool) -> (result: FeedUrl)
    ensures
        result == verdict(url@, debug),
        result == FeedUrl::Allowed ==> (debug && file_scheme(url@)) || (https_scheme(url@) && authority_end(url@, 8) > 8),
        result == FeedUrl::Allowed ==> forall|i: int| 0 <= i < url@.len() ==> graphic(#[trigger] url@[i]),
        result == FeedUrl::Allowed && !debug ==> forall|i: int| 8 <= i < authority_end(url@, 8) ==> #[trigger] url@[i] != b'@',
        result == FeedUrl::Allowed && !debug ==> forall|i: int| 8 <= i < url@.len() ==> #[trigger] url@[i] != b'\\',
{
/* EXECUTABLE_BODY */
}

fn main() {
    // https://x/y
    let ok: [u8; 11] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'x', b'/', b'y'];
    assert(authority_end(ok@, 9) == 9);
    assert(authority_end(ok@, 8) == 9);
    let r = check_feed_url(&ok, false);
    assert(r == FeedUrl::Allowed);
    // https://x
    let bare: [u8; 9] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'x'];
    assert(authority_end(bare@, 9) == 9);
    assert(authority_end(bare@, 8) == 9);
    let r = check_feed_url(&bare, false);
    assert(r == FeedUrl::Allowed);
    // https:///y: no authority.
    let empty_host: [u8; 10] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'/', b'y'];
    assert(authority_end(empty_host@, 8) == 8);
    let r = check_feed_url(&empty_host, false);
    assert(r == FeedUrl::BadAuthority);
    // https://u@x/
    let user: [u8; 12] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'u', b'@', b'x', b'/'];
    assert(authority_end(user@, 11) == 11);
    assert(authority_end(user@, 10) == 11);
    assert(authority_end(user@, 9) == 11);
    assert(authority_end(user@, 8) == 11);
    assert(user@[9] == b'@');
    let r = check_feed_url(&user, false);
    assert(r == FeedUrl::BadAuthority);
    // https://x/@: '@' after the authority is fine.
    let later_at: [u8; 11] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'x', b'/', b'@'];
    assert(authority_end(later_at@, 9) == 9);
    assert(authority_end(later_at@, 8) == 9);
    let r = check_feed_url(&later_at, false);
    assert(r == FeedUrl::Allowed);
    // https://x\y
    let back: [u8; 11] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'x', b'\\', b'y'];
    assert(back@[9] == b'\\');
    let r = check_feed_url(&back, false);
    assert(r == FeedUrl::Backslash);
    // http://x/y
    let http: [u8; 10] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'x', b'/', b'y'];
    let r = check_feed_url(&http, false);
    assert(r == FeedUrl::NotHttps);
    // file:///C
    let file: [u8; 9] = [b'f', b'i', b'l', b'e', b':', b'/', b'/', b'/', b'C'];
    let r = check_feed_url(&file, true);
    assert(r == FeedUrl::Allowed);
    let r = check_feed_url(&file, false);
    assert(r == FeedUrl::NotHttps);
    // https://x y
    let space: [u8; 11] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'x', b' ', b'y'];
    assert(!graphic(space@[9]));
    let r = check_feed_url(&space, false);
    assert(r == FeedUrl::Invalid);
    let none: [u8; 0] = [];
    let r = check_feed_url(&none, true);
    assert(r == FeedUrl::Invalid);
}

}
