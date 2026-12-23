use vstd::prelude::*;

verus! {

fn may_navigate(host_load: bool, main_frame: bool, url: &str) -> (result: bool)
    ensures
        result == (host_load && main_frame && url@ == "about:blank"@),
        !host_load ==> !result,
        !main_frame ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("about:blank");
        reveal_strlit("about:blank#x");
        reveal_strlit("https://outside.example/");
        reveal_strlit("http://localhost:8080/");
        reveal_strlit("file:///etc/passwd");
        reveal_strlit("data:text/html,x");
        reveal_strlit("javascript:alert(1)");
        reveal_strlit("");
        reveal_strlit("about:blan");
    }
    let page = may_navigate(true, true, "about:blank");
    assert(page);
    let own_load = may_navigate(false, true, "about:blank");
    assert(!own_load);
    let frame = may_navigate(true, false, "about:blank");
    assert(!frame);
    let neither = may_navigate(false, false, "about:blank");
    assert(!neither);
    let fragment = may_navigate(true, true, "about:blank#x");
    assert(!fragment);
    let fragment = may_navigate(false, true, "about:blank#x");
    assert(!fragment);
    let shorter = may_navigate(true, true, "about:blan");
    assert(!shorter);
    let web = may_navigate(true, true, "https://outside.example/");
    assert(!web);
    let web = may_navigate(false, true, "https://outside.example/");
    assert(!web);
    let local = may_navigate(true, true, "http://localhost:8080/");
    assert(!local);
    let local = may_navigate(false, true, "http://localhost:8080/");
    assert(!local);
    let file = may_navigate(true, true, "file:///etc/passwd");
    assert(!file);
    let file = may_navigate(false, true, "file:///etc/passwd");
    assert(!file);
    let data = may_navigate(true, true, "data:text/html,x");
    assert(!data);
    let data = may_navigate(false, true, "data:text/html,x");
    assert(!data);
    let script = may_navigate(true, true, "javascript:alert(1)");
    assert(!script);
    let script = may_navigate(false, true, "javascript:alert(1)");
    assert(!script);
    let empty = may_navigate(true, true, "");
    assert(!empty);
    let empty = may_navigate(false, true, "");
    assert(!empty);
}

}
