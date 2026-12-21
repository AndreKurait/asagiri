use vstd::prelude::*;

verus! {

/// `https://`, stated apart from production's HTTPS.
spec fn https_seq() -> Seq<u8> {
    seq![104u8, 116, 116, 112, 115, 58, 47, 47]
}

/// `http://127.0.0.1:`, stated apart from production's LOOPBACK.
spec fn loopback_seq() -> Seq<u8> {
    seq![104u8, 116, 116, 112, 58, 47, 47, 49, 50, 55, 46, 48, 46, 48, 46, 49, 58]
}

/// `http://localhost:`, stated apart from production's LOCALHOST.
spec fn localhost_seq() -> Seq<u8> {
    seq![104u8, 116, 116, 112, 58, 47, 47, 108, 111, 99, 97, 108, 104, 111, 115, 116, 58]
}

spec fn starts_with(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() >= p.len() && forall|k: int| 0 <= k < p.len() ==> #[trigger] s[k] == p[k]
}

/// A byte of an https feed's host (and port): an ASCII letter or digit, or one of `- . :`.
spec fn host_byte(b: u8) -> bool {
    (48 <= b <= 57) || (65 <= b <= 90) || (97 <= b <= 122) || b == 45 || b == 46 || b == 58
}

spec fn digit(b: u8) -> bool {
    48 <= b <= 57
}

/// Where the authority that starts at `i` ends: the first `/` from `i` on, or the end.
spec fn auth_end(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if 0 <= i < s.len() && s[i] != 47u8 { auth_end(s, i + 1) } else { i }
}

/// The feed's origin length: the end of a valid https host, or of a valid local test port; 0 otherwise.
spec fn origin(f: Seq<u8>) -> int {
    if starts_with(f, https_seq()) {
        let e = auth_end(f, 8);
        if e > 8 && forall|k: int| 8 <= k < e ==> host_byte(#[trigger] f[k]) { e } else { 0 }
    } else if starts_with(f, loopback_seq()) || starts_with(f, localhost_seq()) {
        let e = auth_end(f, 17);
        if e > 17 && forall|k: int| 17 <= k < e ==> digit(#[trigger] f[k]) { e } else { 0 }
    } else {
        0
    }
}

proof fn lemma_auth_end(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
    ensures
        i <= auth_end(s, i) <= s.len(),
        auth_end(s, i) == s.len() || s[auth_end(s, i)] == 47u8,
        forall|k: int| i <= k < auth_end(s, i) ==> #[trigger] s[k] != 47u8,
    decreases s.len() - i,
{
    if i < s.len() && s[i] != 47u8 {
        lemma_auth_end(s, i + 1);
    }
}

/* EXECUTABLE_ITEMS */

fn origin_len(feed: &[u8]) -> (result: usize)
    ensures
        result == origin(feed@),
        result != 0 ==> result <= feed@.len() && (result == feed@.len() || feed@[result as int] == 47u8),
        result != 0 ==> (starts_with(feed@, https_seq()) && result > 8) || ((starts_with(feed@, loopback_seq()) || starts_with(feed@, localhost_seq())) && result > 17),
        result != 0 && starts_with(feed@, https_seq()) ==> forall|k: int| 8 <= k < result ==> host_byte(#[trigger] feed@[k]),
        result != 0 && !starts_with(feed@, https_seq()) ==> forall|k: int| 17 <= k < result ==> digit(#[trigger] feed@[k]),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "https://u.org/a.json": the origin is "https://u.org"
    let feed: [u8; 20] = [104, 116, 116, 112, 115, 58, 47, 47, 117, 46, 111, 114, 103, 47, 97, 46, 106, 115, 111, 110];
    let r = origin_len(&feed);
    assert(r == 13) by {
        assert(starts_with(feed@, https_seq()));
        assert(auth_end(feed@, 13) == 13);
        assert(auth_end(feed@, 8) == 13) by { reveal_with_fuel(auth_end, 6); }
    }
    // "https://h:8" without a path: all of it
    let port: [u8; 11] = [104, 116, 116, 112, 115, 58, 47, 47, 104, 58, 56];
    let r = origin_len(&port);
    assert(r == 11) by {
        assert(starts_with(port@, https_seq()));
        assert(auth_end(port@, 8) == 11) by { reveal_with_fuel(auth_end, 4); }
    }
    // "https:///x": no host
    let nohost: [u8; 10] = [104, 116, 116, 112, 115, 58, 47, 47, 47, 120];
    let r = origin_len(&nohost);
    assert(r == 0) by {
        assert(starts_with(nohost@, https_seq()));
        assert(auth_end(nohost@, 8) == 8);
    }
    // "https://a@b/": userinfo is refused
    let user: [u8; 12] = [104, 116, 116, 112, 115, 58, 47, 47, 97, 64, 98, 47];
    let r = origin_len(&user);
    assert(r == 0) by {
        assert(starts_with(user@, https_seq()));
        lemma_auth_end(user@, 8);
        assert(auth_end(user@, 8) == 11) by { reveal_with_fuel(auth_end, 4); }
        assert(!host_byte(user@[9]));
    }
    // "http://u.org/": a plain http feed has no origin
    let plain: [u8; 13] = [104, 116, 116, 112, 58, 47, 47, 117, 46, 111, 114, 103, 47];
    let r = origin_len(&plain);
    assert(r == 0) by {
        assert(plain@[4] != https_seq()[4]);
        assert(!starts_with(plain@, https_seq()));
        assert(!starts_with(plain@, loopback_seq()));
        assert(!starts_with(plain@, localhost_seq()));
    }
    // "http://127.0.0.1:4731/x"
    let test: [u8; 23] = [104, 116, 116, 112, 58, 47, 47, 49, 50, 55, 46, 48, 46, 48, 46, 49, 58, 52, 55, 51, 49, 47, 120];
    let r = origin_len(&test);
    assert(r == 21) by {
        assert(test@[4] != https_seq()[4]);
        assert(!starts_with(test@, https_seq()));
        assert(starts_with(test@, loopback_seq()));
        assert(auth_end(test@, 21) == 21);
        assert(auth_end(test@, 17) == 21) by { reveal_with_fuel(auth_end, 5); }
    }
    // "http://localhost:9"
    let local: [u8; 18] = [104, 116, 116, 112, 58, 47, 47, 108, 111, 99, 97, 108, 104, 111, 115, 116, 58, 57];
    let r = origin_len(&local);
    assert(r == 18) by {
        assert(local@[4] != https_seq()[4]);
        assert(!starts_with(local@, https_seq()));
        assert(starts_with(local@, localhost_seq()));
        assert(auth_end(local@, 17) == 18) by { reveal_with_fuel(auth_end, 2); }
    }
    // "http://localhost:x/": a port is digits
    let named: [u8; 19] = [104, 116, 116, 112, 58, 47, 47, 108, 111, 99, 97, 108, 104, 111, 115, 116, 58, 120, 47];
    let r = origin_len(&named);
    assert(r == 0) by {
        assert(named@[4] != https_seq()[4]);
        assert(!starts_with(named@, https_seq()));
        assert(starts_with(named@, localhost_seq()));
        assert(auth_end(named@, 17) == 18) by { reveal_with_fuel(auth_end, 2); }
        assert(!digit(named@[17]));
    }
    // "http://127.0.0.1:" with no port, and the empty feed
    let bare: [u8; 17] = [104, 116, 116, 112, 58, 47, 47, 49, 50, 55, 46, 48, 46, 48, 46, 49, 58];
    let r = origin_len(&bare);
    assert(r == 0) by {
        assert(bare@[4] != https_seq()[4]);
        assert(!starts_with(bare@, https_seq()));
    }
    let empty: [u8; 0] = [];
    let r = origin_len(&empty);
    assert(r == 0);
}

}
