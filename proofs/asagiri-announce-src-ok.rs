use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `text` (what `str::as_bytes` returns).
spec fn utf8(text: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(text@)
}

// White space (char::is_whitespace) by its UTF-8 bytes: U+0009 to U+000D
// and U+0020 in one byte; U+0085 and U+00A0 in two; U+1680, U+2000 to
// U+200A, U+2028, U+2029, U+202F, U+205F and U+3000 in three.
spec fn ws1(x: u8) -> bool {
    x == 9 || x == 10 || x == 11 || x == 12 || x == 13 || x == 32
}

spec fn ws2(x: u8, y: u8) -> bool {
    x == 0xc2 && (y == 0x85 || y == 0xa0)
}

spec fn ws3(x: u8, y: u8, z: u8) -> bool {
    (x == 0xe1 && y == 0x9a && z == 0x80)
        || (x == 0xe2 && y == 0x80 && ((0x80 <= z && z <= 0x8a) || z == 0xa8 || z == 0xa9 || z == 0xaf))
        || (x == 0xe2 && y == 0x81 && z == 0x9f)
        || (x == 0xe3 && y == 0x80 && z == 0x80)
}

// The length of the white space character starting at `i`, or 0.
spec fn lead_width(b: Seq<u8>, i: int) -> int {
    if 0 <= i && i + 1 <= b.len() && ws1(b[i]) {
        1
    } else if 0 <= i && i + 2 <= b.len() && ws2(b[i], b[i + 1]) {
        2
    } else if 0 <= i && i + 3 <= b.len() && ws3(b[i], b[i + 1], b[i + 2]) {
        3
    } else {
        0
    }
}

// Past the white space from `i`.
spec fn skip_lead(b: Seq<u8>, i: int) -> int
    decreases b.len() - i,
{
    if 0 <= i && lead_width(b, i) > 0 { skip_lead(b, i + lead_width(b, i)) } else { i }
}

// The length of the white space character ending at `e`, not reaching
// before `s`, or 0.
spec fn trail_width(b: Seq<u8>, s: int, e: int) -> int {
    if 0 <= s && s + 1 <= e && e <= b.len() && ws1(b[e - 1]) {
        1
    } else if 0 <= s && s + 2 <= e && e <= b.len() && ws2(b[e - 2], b[e - 1]) {
        2
    } else if 0 <= s && s + 3 <= e && e <= b.len() && ws3(b[e - 3], b[e - 2], b[e - 1]) {
        3
    } else {
        0
    }
}

// Back past the white space that ends at `e`.
spec fn skip_trail(b: Seq<u8>, s: int, e: int) -> int
    decreases e - s,
{
    if trail_width(b, s, e) > 0 { skip_trail(b, s, e - trail_width(b, s, e)) } else { e }
}

// The feed as str::trim leaves it.
spec fn trimmed(b: Seq<u8>) -> Seq<u8> {
    b.subrange(skip_lead(b, 0), skip_trail(b, skip_lead(b, 0), b.len() as int))
}

spec fn https() -> Seq<u8> {
    seq![b'h', b't', b't', b'p', b's', b':', b'/', b'/']
}

spec fn loopback_ip() -> Seq<u8> {
    seq![b'h', b't', b't', b'p', b':', b'/', b'/', b'1', b'2', b'7', b'.', b'0', b'.', b'0', b'.', b'1', b':']
}

spec fn loopback_name() -> Seq<u8> {
    seq![b'h', b't', b't', b'p', b':', b'/', b'/', b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't', b':']
}

spec fn starts(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() >= p.len() && s.subrange(0, p.len() as int) == p
}

// Where the host (8, after https://) or the port (17, after a test feed's
// start) begins, or 0 for any other feed.
spec fn scheme(t: Seq<u8>) -> int {
    if starts(t, https()) {
        8
    } else if starts(t, loopback_ip()) || starts(t, loopback_name()) {
        17
    } else {
        0
    }
}

spec fn alnum(c: u8) -> bool {
    (b'0' <= c && c <= b'9') || (b'a' <= c && c <= b'z') || (b'A' <= c && c <= b'Z')
}

// A host's bytes (https) or a port's (a test feed).
spec fn host_char(c: u8, https: bool) -> bool {
    if https { alnum(c) || c == b'-' || c == b'.' || c == b':' } else { b'0' <= c && c <= b'9' }
}

// The first `/` at or after `p`, or the end.
spec fn slash_from(t: Seq<u8>, p: int) -> int
    decreases t.len() - p,
{
    if p < 0 || p >= t.len() { t.len() as int } else if t[p] == b'/' { p } else { slash_from(t, p + 1) }
}

proof fn lemma_slash_from(t: Seq<u8>, p: int)
    requires
        0 <= p <= t.len(),
    ensures
        p <= slash_from(t, p) <= t.len(),
        slash_from(t, p) < t.len() ==> t[slash_from(t, p)] == b'/',
    decreases t.len() - p,
{
    if p < t.len() && t[p] != b'/' {
        lemma_slash_from(t, p + 1);
    }
}

spec fn path_char(c: u8) -> bool {
    alnum(c) || c == b'-' || c == b'.' || c == b'_' || c == b'/'
}

// A plain path from `from` to the end: nonempty, path bytes only, no `..`.
spec fn path_ok(s: Seq<u8>, from: int) -> bool {
    0 <= from < s.len()
        && (forall|j: int| from <= j < s.len() ==> path_char(#[trigger] s[j]))
        && (forall|j: int| from <= j && j + 1 < s.len() ==> !(#[trigger] s[j] == b'.' && s[j + 1] == b'.'))
}

// `s` is the origin of the (trimmed) feed `t`, `/`, then a plain path.
spec fn allowed(s: Seq<u8>, t: Seq<u8>) -> bool {
    let p = scheme(t);
    let h = slash_from(t, p);
    p > 0
        && h > p
        && (forall|j: int| p <= j < h ==> host_char(#[trigger] t[j], p == 8))
        && h < s.len()
        && s.subrange(0, h) == t.subrange(0, h)
        && s[h] == b'/'
        && path_ok(s, h + 1)
}

fn src_ok(src: &str, feed: Option<&str>) -> (result: bool)
    ensures
        feed is None ==> !result,
        feed is Some ==> result == allowed(utf8(src), trimmed(utf8(feed.unwrap()))),
{
/* EXECUTABLE_BODY */
}

// The retired test's same origin path case.
fn witness_same_origin_path() {
    // https://updates.example.org/announce/0.3.0/forge.png from https://updates.example.org/asagiri.json
    proof {
        reveal_strlit("https://updates.example.org/announce/0.3.0/forge.png");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/announce/0.3.0/forge.png"@);
        reveal_strlit("https://updates.example.org/asagiri.json");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/asagiri.json"@);
    }
    let r = src_ok("https://updates.example.org/announce/0.3.0/forge.png", Some("https://updates.example.org/asagiri.json"));
    proof {
        let f = utf8("https://updates.example.org/asagiri.json");
        let s = utf8("https://updates.example.org/announce/0.3.0/forge.png");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 8) =~= https());
        reveal_with_fuel(slash_from, 21);
        assert(slash_from(f, 8) == 27);
        assert(s.subrange(0, 27) =~= f.subrange(0, 27));
        assert(path_ok(s, 28));
    }
    assert(r);
}

// The retired test's loopback feed case.
fn witness_loopback_feed() {
    // http://127.0.0.1:4731/forge.png from http://127.0.0.1:4731/latest-mac-arm64.json
    proof {
        reveal_strlit("http://127.0.0.1:4731/forge.png");
        vstd::utf8::is_ascii_chars_encode_utf8("http://127.0.0.1:4731/forge.png"@);
        reveal_strlit("http://127.0.0.1:4731/latest-mac-arm64.json");
        vstd::utf8::is_ascii_chars_encode_utf8("http://127.0.0.1:4731/latest-mac-arm64.json"@);
    }
    let r = src_ok("http://127.0.0.1:4731/forge.png", Some("http://127.0.0.1:4731/latest-mac-arm64.json"));
    proof {
        let f = utf8("http://127.0.0.1:4731/latest-mac-arm64.json");
        let s = utf8("http://127.0.0.1:4731/forge.png");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 17) =~= loopback_ip());
        reveal_with_fuel(slash_from, 6);
        assert(slash_from(f, 17) == 21);
        assert(s.subrange(0, 21) =~= f.subrange(0, 21));
        assert(path_ok(s, 22));
    }
    assert(r);
}

// The retired test's bare origin case.
fn witness_bare_origin() {
    // https://updates.example.org/ from https://updates.example.org/asagiri.json
    proof {
        reveal_strlit("https://updates.example.org/");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/"@);
        reveal_strlit("https://updates.example.org/asagiri.json");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/asagiri.json"@);
    }
    let r = src_ok("https://updates.example.org/", Some("https://updates.example.org/asagiri.json"));
    proof {
        let f = utf8("https://updates.example.org/asagiri.json");
        let s = utf8("https://updates.example.org/");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 8) =~= https());
        reveal_with_fuel(slash_from, 21);
        assert(slash_from(f, 8) == 27);
        assert(s.subrange(0, 27) =~= f.subrange(0, 27));
    }
    assert(!r);
}

// The retired test's dot dot case.
fn witness_dot_dot() {
    // https://updates.example.org/a/../b.png from https://updates.example.org/asagiri.json
    proof {
        reveal_strlit("https://updates.example.org/a/../b.png");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/a/../b.png"@);
        reveal_strlit("https://updates.example.org/asagiri.json");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/asagiri.json"@);
    }
    let r = src_ok("https://updates.example.org/a/../b.png", Some("https://updates.example.org/asagiri.json"));
    proof {
        let f = utf8("https://updates.example.org/asagiri.json");
        let s = utf8("https://updates.example.org/a/../b.png");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 8) =~= https());
        reveal_with_fuel(slash_from, 21);
        assert(slash_from(f, 8) == 27);
        assert(s.subrange(0, 27) =~= f.subrange(0, 27));
        assert(s[30] == b'.' && s[31] == b'.');
    }
    assert(!r);
}

// The retired test's query case.
fn witness_query() {
    // https://updates.example.org/a.png?x=1 from https://updates.example.org/asagiri.json
    proof {
        reveal_strlit("https://updates.example.org/a.png?x=1");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/a.png?x=1"@);
        reveal_strlit("https://updates.example.org/asagiri.json");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/asagiri.json"@);
    }
    let r = src_ok("https://updates.example.org/a.png?x=1", Some("https://updates.example.org/asagiri.json"));
    proof {
        let f = utf8("https://updates.example.org/asagiri.json");
        let s = utf8("https://updates.example.org/a.png?x=1");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 8) =~= https());
        reveal_with_fuel(slash_from, 21);
        assert(slash_from(f, 8) == 27);
        assert(s.subrange(0, 27) =~= f.subrange(0, 27));
        assert(!path_char(s[33]));
    }
    assert(!r);
}

// The retired test's look alike host case.
fn witness_look_alike_host() {
    // https://updates.example.org.evil.example/a.png from https://updates.example.org/asagiri.json
    proof {
        reveal_strlit("https://updates.example.org.evil.example/a.png");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org.evil.example/a.png"@);
        reveal_strlit("https://updates.example.org/asagiri.json");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/asagiri.json"@);
    }
    let r = src_ok("https://updates.example.org.evil.example/a.png", Some("https://updates.example.org/asagiri.json"));
    proof {
        let f = utf8("https://updates.example.org/asagiri.json");
        let s = utf8("https://updates.example.org.evil.example/a.png");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 8) =~= https());
        reveal_with_fuel(slash_from, 21);
        assert(slash_from(f, 8) == 27);
        assert(s.subrange(0, 27) =~= f.subrange(0, 27));
    }
    assert(!r);
}

// The retired test's http scheme case.
fn witness_http_scheme() {
    // http://updates.example.org/a.png from https://updates.example.org/asagiri.json
    proof {
        reveal_strlit("http://updates.example.org/a.png");
        vstd::utf8::is_ascii_chars_encode_utf8("http://updates.example.org/a.png"@);
        reveal_strlit("https://updates.example.org/asagiri.json");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/asagiri.json"@);
    }
    let r = src_ok("http://updates.example.org/a.png", Some("https://updates.example.org/asagiri.json"));
    proof {
        let f = utf8("https://updates.example.org/asagiri.json");
        let s = utf8("http://updates.example.org/a.png");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 8) =~= https());
        reveal_with_fuel(slash_from, 21);
        assert(slash_from(f, 8) == 27);
        assert(s.subrange(0, 27)[4] != f.subrange(0, 27)[4]);
    }
    assert(!r);
}

// The retired test's other host case.
fn witness_other_host() {
    // https://example.com/a.png from https://updates.example.org/asagiri.json
    proof {
        reveal_strlit("https://example.com/a.png");
        vstd::utf8::is_ascii_chars_encode_utf8("https://example.com/a.png"@);
        reveal_strlit("https://updates.example.org/asagiri.json");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/asagiri.json"@);
    }
    let r = src_ok("https://example.com/a.png", Some("https://updates.example.org/asagiri.json"));
    proof {
        let f = utf8("https://updates.example.org/asagiri.json");
        let s = utf8("https://example.com/a.png");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 8) =~= https());
        reveal_with_fuel(slash_from, 21);
        assert(slash_from(f, 8) == 27);
    }
    assert(!r);
}

// The retired test's other feed host case.
fn witness_other_feed_host() {
    // https://downloads.example.net/a.png from https://updates.example.org/asagiri.json
    proof {
        reveal_strlit("https://downloads.example.net/a.png");
        vstd::utf8::is_ascii_chars_encode_utf8("https://downloads.example.net/a.png"@);
        reveal_strlit("https://updates.example.org/asagiri.json");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/asagiri.json"@);
    }
    let r = src_ok("https://downloads.example.net/a.png", Some("https://updates.example.org/asagiri.json"));
    proof {
        let f = utf8("https://updates.example.org/asagiri.json");
        let s = utf8("https://downloads.example.net/a.png");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 8) =~= https());
        reveal_with_fuel(slash_from, 21);
        assert(slash_from(f, 8) == 27);
        assert(s.subrange(0, 27)[8] != f.subrange(0, 27)[8]);
    }
    assert(!r);
}

// The retired test's loopback under https case.
fn witness_loopback_under_https() {
    // http://127.0.0.1:4731/forge.png from https://updates.example.org/asagiri.json
    proof {
        reveal_strlit("http://127.0.0.1:4731/forge.png");
        vstd::utf8::is_ascii_chars_encode_utf8("http://127.0.0.1:4731/forge.png"@);
        reveal_strlit("https://updates.example.org/asagiri.json");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/asagiri.json"@);
    }
    let r = src_ok("http://127.0.0.1:4731/forge.png", Some("https://updates.example.org/asagiri.json"));
    proof {
        let f = utf8("https://updates.example.org/asagiri.json");
        let s = utf8("http://127.0.0.1:4731/forge.png");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 8) =~= https());
        reveal_with_fuel(slash_from, 21);
        assert(slash_from(f, 8) == 27);
        assert(s.subrange(0, 27)[4] != f.subrange(0, 27)[4]);
    }
    assert(!r);
}

// The retired test's file scheme case.
fn witness_file_scheme() {
    // file:///etc/passwd from https://updates.example.org/asagiri.json
    proof {
        reveal_strlit("file:///etc/passwd");
        vstd::utf8::is_ascii_chars_encode_utf8("file:///etc/passwd"@);
        reveal_strlit("https://updates.example.org/asagiri.json");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/asagiri.json"@);
    }
    let r = src_ok("file:///etc/passwd", Some("https://updates.example.org/asagiri.json"));
    proof {
        let f = utf8("https://updates.example.org/asagiri.json");
        let s = utf8("file:///etc/passwd");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 8) =~= https());
        reveal_with_fuel(slash_from, 21);
        assert(slash_from(f, 8) == 27);
    }
    assert(!r);
}

// The retired test's blank feed case.
fn witness_blank_feed() {
    // https://updates.example.org/a.png from   
    proof {
        reveal_strlit("https://updates.example.org/a.png");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/a.png"@);
        reveal_strlit("  ");
        vstd::utf8::is_ascii_chars_encode_utf8("  "@);
    }
    let r = src_ok("https://updates.example.org/a.png", Some("  "));
    proof {
        let f = utf8("  ");
        let s = utf8("https://updates.example.org/a.png");
        reveal_with_fuel(skip_lead, 4);
        assert(skip_lead(f, 0) == 2);
        assert(trimmed(f).len() == 0);
    }
    assert(!r);
}

// The retired test's http feed case.
fn witness_http_feed() {
    // https://updates.example.org/a.png from http://updates.example.org/asagiri.json
    proof {
        reveal_strlit("https://updates.example.org/a.png");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/a.png"@);
        reveal_strlit("http://updates.example.org/asagiri.json");
        vstd::utf8::is_ascii_chars_encode_utf8("http://updates.example.org/asagiri.json"@);
    }
    let r = src_ok("https://updates.example.org/a.png", Some("http://updates.example.org/asagiri.json"));
    proof {
        let f = utf8("http://updates.example.org/asagiri.json");
        let s = utf8("https://updates.example.org/a.png");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 8)[4] != https()[4]);
        assert(f.subrange(0, 17)[7] != loopback_ip()[7]);
        assert(f.subrange(0, 17)[7] != loopback_name()[7]);
    }
    assert(!r);
}

// The retired test's userinfo feed case.
fn witness_userinfo_feed() {
    // https://evil.example/a.png from https://user@evil.example/asagiri.json
    proof {
        reveal_strlit("https://evil.example/a.png");
        vstd::utf8::is_ascii_chars_encode_utf8("https://evil.example/a.png"@);
        reveal_strlit("https://user@evil.example/asagiri.json");
        vstd::utf8::is_ascii_chars_encode_utf8("https://user@evil.example/asagiri.json"@);
    }
    let r = src_ok("https://evil.example/a.png", Some("https://user@evil.example/asagiri.json"));
    proof {
        let f = utf8("https://user@evil.example/asagiri.json");
        let s = utf8("https://evil.example/a.png");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 8) =~= https());
        reveal_with_fuel(slash_from, 19);
        assert(slash_from(f, 8) == 25);
        assert(!host_char(f[12], true));
    }
    assert(!r);
}

// The retired test's other port case.
fn witness_other_port() {
    // http://127.0.0.1:9/forge.png from http://127.0.0.1:4731/latest.json
    proof {
        reveal_strlit("http://127.0.0.1:9/forge.png");
        vstd::utf8::is_ascii_chars_encode_utf8("http://127.0.0.1:9/forge.png"@);
        reveal_strlit("http://127.0.0.1:4731/latest.json");
        vstd::utf8::is_ascii_chars_encode_utf8("http://127.0.0.1:4731/latest.json"@);
    }
    let r = src_ok("http://127.0.0.1:9/forge.png", Some("http://127.0.0.1:4731/latest.json"));
    proof {
        let f = utf8("http://127.0.0.1:4731/latest.json");
        let s = utf8("http://127.0.0.1:9/forge.png");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 17) =~= loopback_ip());
        reveal_with_fuel(slash_from, 6);
        assert(slash_from(f, 17) == 21);
        assert(s.subrange(0, 21)[17] != f.subrange(0, 21)[17]);
    }
    assert(!r);
}

// The retired test's loopback src https feed case.
fn witness_loopback_src_https_feed() {
    // http://127.0.0.1:4731/forge.png from https://updates.example.org/asagiri.json
    proof {
        reveal_strlit("http://127.0.0.1:4731/forge.png");
        vstd::utf8::is_ascii_chars_encode_utf8("http://127.0.0.1:4731/forge.png"@);
        reveal_strlit("https://updates.example.org/asagiri.json");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/asagiri.json"@);
    }
    let r = src_ok("http://127.0.0.1:4731/forge.png", Some("https://updates.example.org/asagiri.json"));
    proof {
        let f = utf8("https://updates.example.org/asagiri.json");
        let s = utf8("http://127.0.0.1:4731/forge.png");
        assert(skip_lead(f, 0) == 0);
        assert(skip_trail(f, 0, f.len() as int) == f.len());
        assert(trimmed(f) =~= f);
        assert(f.subrange(0, 8) =~= https());
        reveal_with_fuel(slash_from, 21);
        assert(slash_from(f, 8) == 27);
        assert(s.subrange(0, 27)[4] != f.subrange(0, 27)[4]);
    }
    assert(!r);
}

// White space around the feed comes off, as str::trim takes it.
fn witness_trimmed_feed() {
    proof {
        reveal_strlit("https://updates.example.org/a.png");
        vstd::utf8::is_ascii_chars_encode_utf8("https://updates.example.org/a.png"@);
        reveal_strlit("\t https://updates.example.org\r\n");
        vstd::utf8::is_ascii_chars_encode_utf8("\t https://updates.example.org\r\n"@);
    }
    let r = src_ok("https://updates.example.org/a.png", Some("\t https://updates.example.org\r\n"));
    proof {
        let f = utf8("\t https://updates.example.org\r\n");
        let s = utf8("https://updates.example.org/a.png");
        reveal_with_fuel(skip_lead, 4);
        reveal_with_fuel(skip_trail, 4);
        assert(skip_lead(f, 0) == 2);
        assert(skip_trail(f, 2, f.len() as int) == f.len() - 2);
        let t = trimmed(f);
        assert(t =~= f.subrange(2, f.len() - 2));
        assert(t.subrange(0, 8) =~= https());
        reveal_with_fuel(slash_from, 22);
        assert(slash_from(t, 8) == 27);
        assert(s.subrange(0, 27) =~= t.subrange(0, 27));
        assert(path_ok(s, 28));
    }
    assert(r);
}

fn main() {
    // No feed configured (the default): nothing is fetched.
    let r = src_ok("https://updates.example.org/a.png", None);
    assert(!r);
    witness_same_origin_path();
    witness_loopback_feed();
    witness_bare_origin();
    witness_dot_dot();
    witness_query();
    witness_look_alike_host();
    witness_http_scheme();
    witness_other_host();
    witness_other_feed_host();
    witness_loopback_under_https();
    witness_file_scheme();
    witness_blank_feed();
    witness_http_feed();
    witness_userinfo_feed();
    witness_other_port();
    witness_loopback_src_https_feed();
    witness_trimmed_feed();
}

}
