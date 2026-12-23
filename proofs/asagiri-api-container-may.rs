use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `str::starts_with` over UTF-8 bytes: `b` begins with `w`.
spec fn starts(b: Seq<u8>, w: Seq<u8>) -> bool {
    w.len() <= b.len() && forall|k: int| 0 <= k < w.len() ==> b[k] == w[k]
}

/// `/asagiri/plugins` itself or anything under it.
spec fn plugins(path: Seq<char>) -> bool {
    path == "/asagiri/plugins"@ || starts(encode_utf8(path), encode_utf8("/asagiri/plugins/"@))
}

/// `/asagiri` itself or anything under it.
spec fn asagiri(path: Seq<char>) -> bool {
    path == "/asagiri"@ || starts(encode_utf8(path), encode_utf8("/asagiri/"@))
}

spec fn reads(method: Seq<char>) -> bool {
    method == "GET"@ || method == "HEAD"@
}

/// The one change of Asagiri's own a container may ask for.
spec fn wake(method: Seq<char>, path: Seq<char>) -> bool {
    method == "POST"@ && path == "/asagiri/wake"@
}

spec fn may(method: Seq<char>, path: Seq<char>) -> bool {
    !plugins(path) && (!asagiri(path) || reads(method) || wake(method, path))
}

proof fn directory_bytes()
    ensures
        encode_utf8("/asagiri/plugins/"@) =~= PLUGINS_DIR@,
        encode_utf8("/asagiri/"@) =~= PLUGINS_DIR@.subrange(0, 9),
{
    reveal_strlit("/asagiri/plugins/");
    reveal_strlit("/asagiri/");
    is_ascii_chars_encode_utf8("/asagiri/plugins/"@);
    is_ascii_chars_encode_utf8("/asagiri/"@);
}

fn container_may(method: &str, path: &str) -> (result: bool)
    ensures
        result == may(method@, path@),
        plugins(path@) ==> !result,
        !plugins(path@) && !asagiri(path@) ==> result,
        asagiri(path@) && !plugins(path@) && reads(method@) ==> result,
        asagiri(path@) && !reads(method@) && !wake(method@, path@) ==> !result,
{
/* EXECUTABLE_BODY */
}

// The witnesses get a prover of their own: checked after a rejected body in the same solver,
// they ran out of its resource limit at 30% of the default budget on x86-64 Linux.
#[verifier::spinoff_prover]
fn main() {
    proof {
        reveal_strlit("GET");
        reveal_strlit("HEAD");
        reveal_strlit("POST");
        reveal_strlit("PATCH");
        reveal_strlit("/asagiri");
        reveal_strlit("/asagiri/");
        reveal_strlit("/asagiri/plugins");
        reveal_strlit("/asagiri/plugins/");
        reveal_strlit("/asagiri/plugins/install");
        reveal_strlit("/asagiri/plugins2");
        reveal_strlit("/asagiri/wake");
        reveal_strlit("/asagiri/registry-mirrors");
        reveal_strlit("/asagirix");
        reveal_strlit("/containers/create");
        is_ascii_chars_encode_utf8("/asagiri"@);
        is_ascii_chars_encode_utf8("/asagiri/"@);
        is_ascii_chars_encode_utf8("/asagiri/plugins"@);
        is_ascii_chars_encode_utf8("/asagiri/plugins/"@);
        is_ascii_chars_encode_utf8("/asagiri/plugins/install"@);
        is_ascii_chars_encode_utf8("/asagiri/plugins2"@);
        is_ascii_chars_encode_utf8("/asagiri/wake"@);
        is_ascii_chars_encode_utf8("/asagiri/registry-mirrors"@);
        is_ascii_chars_encode_utf8("/asagirix"@);
        is_ascii_chars_encode_utf8("/containers/create"@);
    }
    // Plugins: refused for every method, the directory itself too.
    let r = container_may("GET", "/asagiri/plugins");
    assert(!r);
    let r = container_may("HEAD", "/asagiri/plugins/install");
    assert(!r);
    // Asagiri's own: reads open, changes closed but the wake.
    assert(encode_utf8("/asagiri/registry-mirrors"@)[9] != encode_utf8("/asagiri/plugins/"@)[9]);
    let r = container_may("GET", "/asagiri/registry-mirrors");
    assert(r);
    let r = container_may("POST", "/asagiri");
    assert(!r);
    let r = container_may("PATCH", "/asagiri/wake");
    assert(!r);
    let r = container_may("POST", "/asagiri/wake");
    assert(r);
    // A sibling of the plugins directory is an ordinary endpoint of Asagiri's.
    assert(encode_utf8("/asagiri/plugins2"@)[16] != encode_utf8("/asagiri/plugins/"@)[16]);
    let r = container_may("GET", "/asagiri/plugins2");
    assert(r);
    let r = container_may("POST", "/asagiri/plugins2");
    assert(!r);
    // Outside /asagiri: everything, by this check.
    assert(encode_utf8("/containers/create"@)[1] != encode_utf8("/asagiri/"@)[1]);
    let r = container_may("POST", "/containers/create");
    assert(r);
    assert(encode_utf8("/asagirix"@).len() < encode_utf8("/asagiri/"@).len() || encode_utf8("/asagirix"@)[8] != encode_utf8("/asagiri/"@)[8]);
    let r = container_may("POST", "/asagirix");
    assert(r);
}

}
