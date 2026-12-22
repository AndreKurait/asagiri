use vstd::prelude::*;

verus! {

fn status_is_done(status: u16, action: &str) -> (result: bool)
    ensures
        200 <= status < 300 ==> result,
        status == 304 ==> result,
        status == 404 ==> (result <==> (action@ == "stop"@ || action@ == "remove"@)),
        !(200 <= status < 300) && status != 304 && status != 404 ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("stop");
        reveal_strlit("remove");
        reveal_strlit("start");
        reveal_strlit("restart");
        reveal_strlit("stops");
        reveal_strlit("");
    }
    let ok = status_is_done(200, "start");
    assert(ok);
    let ok = status_is_done(204, "start");
    assert(ok);
    let ok = status_is_done(299, "start");
    assert(ok);
    let ok = status_is_done(304, "start");
    assert(ok);
    let ok = status_is_done(404, "stop");
    assert(ok);
    let ok = status_is_done(404, "remove");
    assert(ok);
    let refused = status_is_done(404, "start");
    assert(!refused);
    let refused = status_is_done(404, "restart");
    assert(!refused);
    let refused = status_is_done(404, "stops");
    assert(!refused);
    let refused = status_is_done(404, "");
    assert(!refused);
    let refused = status_is_done(199, "stop");
    assert(!refused);
    let refused = status_is_done(300, "stop");
    assert(!refused);
    let refused = status_is_done(303, "stop");
    assert(!refused);
    let refused = status_is_done(305, "stop");
    assert(!refused);
    let refused = status_is_done(403, "stop");
    assert(!refused);
    let refused = status_is_done(405, "remove");
    assert(!refused);
    let refused = status_is_done(409, "start");
    assert(!refused);
    let refused = status_is_done(500, "stop");
    assert(!refused);
    let refused = status_is_done(0, "stop");
    assert(!refused);
    let refused = status_is_done(u16::MAX, "stop");
    assert(!refused);
}

}
