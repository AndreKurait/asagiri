use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// A byte an MSI URL may hold: visible ASCII, '!' to '~', except a backslash.
spec fn url_byte(b: u8) -> bool {
    0x21 <= b <= 0x7e && b != b'\\'
}

spec fn file_scheme(s: Seq<u8>) -> bool {
    s.len() >= 8 && s[0] == b'f' && s[1] == b'i' && s[2] == b'l' && s[3] == b'e' && s[4] == b':' && s[5] == b'/'
        && s[6] == b'/' && s[7] == b'/'
}

spec fn https_scheme(s: Seq<u8>) -> bool {
    s.len() >= 8 && s[0] == b'h' && s[1] == b't' && s[2] == b't' && s[3] == b'p' && s[4] == b's' && s[5] == b':'
        && s[6] == b'/' && s[7] == b'/'
}

spec fn query(b: u8) -> bool {
    b == b'?' || b == b'#'
}

// Where the last segment of the first `end` bytes starts: just after their last '/', or 0.
spec fn name_start(s: Seq<u8>, end: int) -> int
    decreases end,
{
    if end <= 0 {
        0
    } else if s[end - 1] == b'/' {
        end
    } else {
        name_start(s, end - 1)
    }
}

// The answer for a URL, check by check in the order production made them before the byte rewrite.
spec fn verdict(s: Seq<u8>, debug: bool) -> MsiUrl {
    let file = debug && file_scheme(s);
    if s.len() == 0 || exists|i: int| 0 <= i < s.len() && !url_byte(#[trigger] s[i]) {
        MsiUrl::Invalid
    } else if !file && !https_scheme(s) {
        MsiUrl::NotHttps
    } else if exists|i: int| 8 <= i < s.len() && query(#[trigger] s[i]) {
        if file { MsiUrl::FileQuery } else { MsiUrl::Query }
    } else if !file && forall|i: int| 8 <= i < s.len() ==> #[trigger] s[i] != b'/' {
        MsiUrl::NoPath
    } else if !file && (s[8] == b'/' || exists|i: int|
        8 <= i < s.len() && #[trigger] s[i] == b'@' && forall|k: int| 8 <= k < i ==> #[trigger] s[k] != b'/') {
        MsiUrl::BadAuthority
    } else {
        MsiUrl::Name(name_start(s, s.len() as int) as usize)
    }
}

proof fn name_facts(s: Seq<u8>, end: int)
    requires
        0 <= end <= s.len(),
    ensures
        0 <= name_start(s, end) <= end,
        name_start(s, end) > 0 ==> s[name_start(s, end) - 1] == b'/',
        forall|k: int| name_start(s, end) <= k < end ==> #[trigger] s[k] != b'/',
    decreases end,
{
    if end > 0 && s[end - 1] != b'/' {
        name_facts(s, end - 1);
    }
}

fn msi_url_name(url: &[u8], debug: bool) -> (result: MsiUrl)
    ensures
        result == verdict(url@, debug),
        match result {
            MsiUrl::Name(start) => 8 <= start <= url@.len() && url@[start - 1] == b'/'
                && (forall|k: int| start <= k < url@.len() ==> #[trigger] url@[k] != b'/')
                && (forall|k: int| 0 <= k < url@.len() ==> url_byte(#[trigger] url@[k]))
                && (forall|k: int| 8 <= k < url@.len() ==> !query(#[trigger] url@[k])),
            _ => true,
        },
        (result is Name && !debug) ==> https_scheme(url@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // https://x/a/N
    let ok: [u8; 13] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'x', b'/', b'a', b'/', b'N'];
    assert(name_start(ok@, 12) == 12);
    assert(name_start(ok@, 13) == 12);
    assert(ok@[9] == b'/');
    let r = msi_url_name(&ok, false);
    assert(r == MsiUrl::Name(12));
    // https://x/ : the name is empty, for the name check to refuse.
    let trailing: [u8; 10] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'x', b'/'];
    assert(trailing@[9] == b'/');
    let r = msi_url_name(&trailing, false);
    assert(r == MsiUrl::Name(10));
    // https://x
    let no_path: [u8; 9] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'x'];
    let r = msi_url_name(&no_path, false);
    assert(r == MsiUrl::NoPath);
    // https:///N
    let no_host: [u8; 10] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'/', b'N'];
    let r = msi_url_name(&no_host, false);
    assert(r == MsiUrl::BadAuthority);
    // https://u@x/N
    let user: [u8; 13] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'u', b'@', b'x', b'/', b'N'];
    assert(user@[9] == b'@');
    let r = msi_url_name(&user, false);
    assert(r == MsiUrl::BadAuthority);
    // https://x/u@N : '@' in the path is the name check's to refuse.
    let path_at: [u8; 13] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'x', b'/', b'u', b'@', b'N'];
    assert(path_at@[9] == b'/');
    assert(name_start(path_at@, 10) == 10);
    assert(name_start(path_at@, 11) == 10);
    assert(name_start(path_at@, 12) == 10);
    assert(name_start(path_at@, 13) == 10);
    let r = msi_url_name(&path_at, false);
    assert(r == MsiUrl::Name(10));
    // https://x/N?y
    let q: [u8; 13] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'x', b'/', b'N', b'?', b'y'];
    assert(query(q@[11]));
    let r = msi_url_name(&q, false);
    assert(r == MsiUrl::Query);
    // http://x/N
    let http: [u8; 10] = [b'h', b't', b't', b'p', b':', b'/', b'/', b'x', b'/', b'N'];
    let r = msi_url_name(&http, true);
    assert(r == MsiUrl::NotHttps);
    // file:///C/N
    let file: [u8; 11] = [b'f', b'i', b'l', b'e', b':', b'/', b'/', b'/', b'C', b'/', b'N'];
    assert(name_start(file@, 10) == 10);
    assert(name_start(file@, 11) == 10);
    let r = msi_url_name(&file, true);
    assert(r == MsiUrl::Name(10));
    let r = msi_url_name(&file, false);
    assert(r == MsiUrl::NotHttps);
    // file:///N#
    let file_q: [u8; 10] = [b'f', b'i', b'l', b'e', b':', b'/', b'/', b'/', b'N', b'#'];
    assert(query(file_q@[9]));
    let r = msi_url_name(&file_q, true);
    assert(r == MsiUrl::FileQuery);
    // https://x\N
    let back: [u8; 11] = [b'h', b't', b't', b'p', b's', b':', b'/', b'/', b'x', b'\\', b'N'];
    assert(!url_byte(back@[9]));
    let r = msi_url_name(&back, false);
    assert(r == MsiUrl::Invalid);
    let none: [u8; 0] = [];
    let r = msi_url_name(&none, true);
    assert(r == MsiUrl::Invalid);
}

}
