use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `str::starts_with` over UTF-8 bytes: `b` begins with `w`.
spec fn starts(b: Seq<u8>, w: Seq<u8>) -> bool {
    w.len() <= b.len() && forall|k: int| 0 <= k < w.len() ==> b[k] == w[k]
}

/// `str::ends_with` over UTF-8 bytes: `b` ends with `w`.
spec fn ends(b: Seq<u8>, w: Seq<u8>) -> bool {
    w.len() <= b.len() && forall|k: int| 0 <= k < w.len() ==> b[b.len() - w.len() + k] == w[k]
}

/// `PUT /containers/{id}/archive`: an upload into a container.
spec fn archive_upload(method: Seq<char>, path: Seq<char>) -> bool {
    method == "PUT"@ && starts(encode_utf8(path), encode_utf8("/containers/"@))
        && ends(encode_utf8(path), encode_utf8("/archive"@))
}

/// `POST /asagiri/containers/{id}/upper`: a container's upper layer.
spec fn upper_upload(method: Seq<char>, path: Seq<char>) -> bool {
    method == "POST"@ && starts(encode_utf8(path), encode_utf8("/asagiri/containers/"@))
        && ends(encode_utf8(path), encode_utf8("/upper"@))
}

/// `docker load`, `docker import` (and a pull) and `docker build`.
spec fn image_upload(method: Seq<char>, path: Seq<char>) -> bool {
    method == "POST"@ && (path == "/images/load"@ || path == "/images/create"@ || path == "/build"@)
}

spec fn streams(method: Seq<char>, path: Seq<char>) -> bool {
    archive_upload(method, path) || upper_upload(method, path) || image_upload(method, path)
}

proof fn words()
    ensures
        encode_utf8("/containers/"@) =~= CONTAINERS@,
        encode_utf8("/archive"@) =~= ARCHIVE@,
        encode_utf8("/asagiri/containers/"@) =~= ASAGIRI_CONTAINERS@,
        encode_utf8("/upper"@) =~= UPPER@,
        "PUT"@ != "POST"@,
{
    reveal_strlit("/containers/");
    reveal_strlit("/archive");
    reveal_strlit("/asagiri/containers/");
    reveal_strlit("/upper");
    reveal_strlit("PUT");
    reveal_strlit("POST");
    is_ascii_chars_encode_utf8("/containers/"@);
    is_ascii_chars_encode_utf8("/archive"@);
    is_ascii_chars_encode_utf8("/asagiri/containers/"@);
    is_ascii_chars_encode_utf8("/upper"@);
    assert("PUT"@.len() != "POST"@.len());
}

fn streams_body(method: &str, path: &str) -> (result: bool)
    ensures
        result == streams(method@, path@),
        archive_upload(method@, path@) ==> result,
        upper_upload(method@, path@) ==> result,
        image_upload(method@, path@) ==> result,
        method@ != "PUT"@ && method@ != "POST"@ ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        words();
        reveal_strlit("PUT");
        reveal_strlit("POST");
        reveal_strlit("GET");
        reveal_strlit("/containers/abc/archive");
        reveal_strlit("/containers/archive");
        reveal_strlit("/containers/abc/archives");
        reveal_strlit("/asagiri/containers/abc/upper");
        reveal_strlit("/images/load");
        reveal_strlit("/images/create");
        reveal_strlit("/build");
        reveal_strlit("/images/loadx");
        reveal_strlit("/containers/abc");
        is_ascii_chars_encode_utf8("/containers/abc/archive"@);
        is_ascii_chars_encode_utf8("/containers/archive"@);
        is_ascii_chars_encode_utf8("/containers/abc/archives"@);
        is_ascii_chars_encode_utf8("/asagiri/containers/abc/upper"@);
        is_ascii_chars_encode_utf8("/containers/abc"@);
        is_ascii_chars_encode_utf8("/build"@);
    }
    // An archive upload, and one where the prefix and suffix share the `/`.
    let r = streams_body("PUT", "/containers/abc/archive");
    assert(r);
    let r = streams_body("PUT", "/containers/archive");
    assert(r);
    // Another method, another suffix, a path that is too short.
    assert("GET"@ != "PUT"@ && "GET"@ != "POST"@);
    let r = streams_body("GET", "/containers/abc/archive");
    assert(!r);
    assert(encode_utf8("/containers/abc/archives"@)[23] != encode_utf8("/archive"@)[7]);
    let r = streams_body("PUT", "/containers/abc/archives");
    assert(!r);
    assert(encode_utf8("/containers/abc"@).len() == 15);
    assert(encode_utf8("/containers/abc"@)[14] == 0x63u8);
    let r = streams_body("PUT", "/containers/abc");
    assert(!r);
    // A POST archive is not this upload; a container's upper layer is.
    assert(encode_utf8("/containers/abc/archive"@)[1] != encode_utf8("/asagiri/containers/"@)[1]);
    let r = streams_body("POST", "/containers/abc/archive");
    assert(!r);
    let r = streams_body("POST", "/asagiri/containers/abc/upper");
    assert(r);
    let r = streams_body("PUT", "/asagiri/containers/abc/upper");
    assert(!r);
    // The three image endpoints, exactly.
    let r = streams_body("POST", "/images/load");
    assert(r);
    let r = streams_body("POST", "/images/create");
    assert(r);
    let r = streams_body("POST", "/build");
    assert(r);
    assert(encode_utf8("/build"@).len() == 6);
    let r = streams_body("PUT", "/build");
    assert(!r);
}

}
