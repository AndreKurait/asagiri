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

spec fn reads(method: Seq<char>) -> bool {
    method == "GET"@ || method == "HEAD"@
}

/// The requests that change the host's engine, its store or its settings:
/// for the host's own programs only.
spec fn host_only(m: Seq<char>, p: Seq<char>) -> bool {
    (m == "POST"@ && p == "/asagiri/storage"@)
    || (m == "POST"@ && p == "/asagiri/storage/check"@)
    || (m == "POST"@ && p == "/asagiri/storage/reset"@)
    || (m == "POST"@ && p == "/asagiri/storage/retry"@)
    || (m == "POST"@ && p == "/asagiri/storage/reclaim"@)
    || (m == "DELETE"@ && p == "/asagiri/storage/old"@)
    || (m == "POST"@ && p == "/asagiri/proxy"@)
    || (m == "PUT"@ && p == "/asagiri/proxy/system"@)
    || (m == "POST"@ && p == "/asagiri/registry-mirrors"@)
    || (m == "POST"@ && p == "/asagiri/daemon-config"@)
    || (m == "PUT"@ && p == "/asagiri/addresses"@)
    || (m == "POST"@ && p == "/asagiri/domains"@)
    || (m == "DELETE"@ && p == "/asagiri/domains"@)
    || (m == "POST"@ && p == "/asagiri/resources"@)
    || (m == "POST"@ && p == "/asagiri/builder"@)
    || (m == "POST"@ && p == "/asagiri/builder/update"@)
    || (m == "POST"@ && p == "/asagiri/fs-events"@)
    || (m == "POST"@ && p == "/asagiri/win-ports"@)
    || (m == "PUT"@ && p == "/asagiri/roots/host"@)
    || (m == "PUT"@ && p == "/asagiri/update-auto"@)
    || (m == "POST"@ && p == "/asagiri/wsl"@)
    || (m == "POST"@ && p == "/asagiri/keeper/stop"@)
}

proof fn directory_bytes()
    ensures
        encode_utf8("/asagiri/plugins/"@) =~= PLUGINS_DIR@,
{
    reveal_strlit("/asagiri/plugins/");
    is_ascii_chars_encode_utf8("/asagiri/plugins/"@);
}

proof fn methods_differ()
    ensures
        "GET"@ != "POST"@, "GET"@ != "PUT"@, "GET"@ != "DELETE"@,
        "HEAD"@ != "POST"@, "HEAD"@ != "PUT"@, "HEAD"@ != "DELETE"@,
{
    reveal_strlit("GET");
    reveal_strlit("HEAD");
    reveal_strlit("POST");
    reveal_strlit("PUT");
    reveal_strlit("DELETE");
}

fn wsl_may(method: &str, path: &str) -> (result: bool)
    ensures
        result == !((plugins(path@) && !reads(method@)) || host_only(method@, path@)),
        reads(method@) ==> result,
        plugins(path@) && !reads(method@) ==> !result,
        host_only(method@, path@) ==> !result,
        !plugins(path@) && !host_only(method@, path@) ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("GET");
        reveal_strlit("HEAD");
        reveal_strlit("POST");
        reveal_strlit("PUT");
        reveal_strlit("DELETE");
        reveal_strlit("/asagiri/plugins");
        reveal_strlit("/asagiri/plugins/");
        reveal_strlit("/asagiri/plugins/install");
        reveal_strlit("/asagiri/storage");
        reveal_strlit("/asagiri/storage/old");
        reveal_strlit("/asagiri/keeper/stop");
        reveal_strlit("/asagiri/roots/host");
        reveal_strlit("/asagiri/domains");
        is_ascii_chars_encode_utf8("/asagiri/plugins"@);
        is_ascii_chars_encode_utf8("/asagiri/plugins/"@);
        is_ascii_chars_encode_utf8("/asagiri/plugins/install"@);
        is_ascii_chars_encode_utf8("/asagiri/storage"@);
    }
    // Plugins: read, never changed.
    let r = wsl_may("GET", "/asagiri/plugins");
    assert(r);
    let r = wsl_may("HEAD", "/asagiri/plugins/install");
    assert(r);
    let r = wsl_may("POST", "/asagiri/plugins/install");
    assert(!r);
    let r = wsl_may("DELETE", "/asagiri/plugins");
    assert(!r);
    // Host administration: refused for the listed method only.
    let r = wsl_may("POST", "/asagiri/storage");
    assert(!r);
    let r = wsl_may("GET", "/asagiri/storage");
    assert(r);
    let r = wsl_may("DELETE", "/asagiri/storage/old");
    assert(!r);
    let r = wsl_may("POST", "/asagiri/keeper/stop");
    assert(!r);
    let r = wsl_may("PUT", "/asagiri/roots/host");
    assert(!r);
    let r = wsl_may("DELETE", "/asagiri/domains");
    assert(!r);
    proof {
        reveal_strlit("/asagiri/proxy/system");
        reveal_strlit("/asagiri/addresses");
        is_ascii_chars_encode_utf8("/asagiri/domains"@);
    }
    assert(encode_utf8("/asagiri/domains"@)[9] != encode_utf8("/asagiri/plugins/"@)[9]);
    let r = wsl_may("PUT", "/asagiri/domains");
    assert(r);
    // The automatic-update setting: changed on the host only, its PUT is
    // refused; the other methods on the path are not.
    proof {
        reveal_strlit("/asagiri/update-auto");
        is_ascii_chars_encode_utf8("/asagiri/update-auto"@);
    }
    let r = wsl_may("PUT", "/asagiri/update-auto");
    assert(!r);
    let r = wsl_may("GET", "/asagiri/update-auto");
    assert(r);
    assert(encode_utf8("/asagiri/update-auto"@)[9] != encode_utf8("/asagiri/plugins/"@)[9]);
    let r = wsl_may("POST", "/asagiri/update-auto");
    assert(r);
}

}
