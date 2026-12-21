use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `s` begins with the bytes of `prefix`.
spec fn starts_with(s: Seq<u8>, prefix: Seq<u8>) -> bool {
    s.len() >= prefix.len() && s.subrange(0, prefix.len() as int) == prefix
}

spec fn https() -> Seq<u8> {
    seq![104u8, 116, 116, 112, 115, 58, 47, 47]
}

spec fn file() -> Seq<u8> {
    seq![102u8, 105, 108, 101, 58, 47, 47, 47]
}

/// An eight-byte prefix matches exactly when each of its bytes does.
proof fn lemma_prefix8(s: Seq<u8>, p: Seq<u8>)
    requires
        p.len() == 8,
        s.len() >= 8,
    ensures
        (s.subrange(0, 8) == p) <==> (s[0] == p[0] && s[1] == p[1] && s[2] == p[2] && s[3] == p[3]
            && s[4] == p[4] && s[5] == p[5] && s[6] == p[6] && s[7] == p[7]),
{
    if s[0] == p[0] && s[1] == p[1] && s[2] == p[2] && s[3] == p[3] && s[4] == p[4] && s[5] == p[5] && s[6] == p[6] && s[7] == p[7] {
        assert(s.subrange(0, 8) =~= p);
    }
    if s.subrange(0, 8) == p {
        assert(s.subrange(0, 8)[0] == s[0] && s.subrange(0, 8)[1] == s[1] && s.subrange(0, 8)[2] == s[2] && s.subrange(0, 8)[3] == s[3]);
        assert(s.subrange(0, 8)[4] == s[4] && s.subrange(0, 8)[5] == s[5] && s.subrange(0, 8)[6] == s[6] && s.subrange(0, 8)[7] == s[7]);
    }
}

fn feed_address(url: &[u8], debug: bool) -> (result: FeedAddress)
    ensures
        url@.len() == 0 ==> result == FeedAddress::Disabled,
        url@.len() > 0 && starts_with(url@, https()) ==> result == FeedAddress::Accepted,
        url@.len() > 0 && debug && starts_with(url@, file()) ==> result == FeedAddress::Accepted,
        url@.len() > 0 && !starts_with(url@, https()) && !(debug && starts_with(url@, file())) ==> result == FeedAddress::NotHttps,
        !debug && result == FeedAddress::Accepted ==> starts_with(url@, https()),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = feed_address(&empty, true);
    assert(r == FeedAddress::Disabled);
    // "https://"
    let bare: [u8; 8] = [104, 116, 116, 112, 115, 58, 47, 47];
    let r = feed_address(&bare, false);
    assert(bare@.subrange(0, 8) =~= https());
    assert(r == FeedAddress::Accepted);
    // "https:/x"
    let one_slash: [u8; 8] = [104, 116, 116, 112, 115, 58, 47, 120];
    let r = feed_address(&one_slash, true);
    assert(one_slash@.subrange(0, 8) != https()) by {
        assert(one_slash@.subrange(0, 8)[7] == 120u8);
    }
    assert(one_slash@.subrange(0, 8) != file()) by {
        assert(one_slash@.subrange(0, 8)[0] == 104u8);
    }
    assert(r == FeedAddress::NotHttps);
    // "http://x"
    let http: [u8; 8] = [104, 116, 116, 112, 58, 47, 47, 120];
    let r = feed_address(&http, true);
    assert(http@.subrange(0, 8) != https()) by {
        assert(http@.subrange(0, 8)[4] == 58u8);
    }
    assert(http@.subrange(0, 8) != file()) by {
        assert(http@.subrange(0, 8)[0] == 104u8);
    }
    assert(r == FeedAddress::NotHttps);
    // "HTTPS://"
    let upper: [u8; 8] = [72, 84, 84, 80, 83, 58, 47, 47];
    let r = feed_address(&upper, false);
    assert(upper@.subrange(0, 8) != https()) by {
        assert(upper@.subrange(0, 8)[0] == 72u8);
    }
    assert(r == FeedAddress::NotHttps);
    // "https:/" is one byte short
    let short: [u8; 7] = [104, 116, 116, 112, 115, 58, 47];
    let r = feed_address(&short, true);
    assert(r == FeedAddress::NotHttps);
    // "file:///x" only in a debug build
    let local: [u8; 9] = [102, 105, 108, 101, 58, 47, 47, 47, 120];
    let r = feed_address(&local, true);
    assert(local@.subrange(0, 8) =~= file());
    assert(r == FeedAddress::Accepted);
    let r = feed_address(&local, false);
    assert(local@.subrange(0, 8) != https()) by {
        assert(local@.subrange(0, 8)[0] == 102u8);
    }
    assert(r == FeedAddress::NotHttps);
    // "file://x" (a host, not the local file system) is refused
    let host: [u8; 8] = [102, 105, 108, 101, 58, 47, 47, 120];
    let r = feed_address(&host, true);
    assert(host@.subrange(0, 8) != https()) by {
        assert(host@.subrange(0, 8)[0] == 102u8);
    }
    assert(host@.subrange(0, 8) != file()) by {
        assert(host@.subrange(0, 8)[7] == 120u8);
    }
    assert(r == FeedAddress::NotHttps);
}

}
