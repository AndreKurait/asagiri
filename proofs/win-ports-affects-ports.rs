use vstd::prelude::*;

verus! {

/// `POST`.
spec fn post_w() -> Seq<u8> {
    seq![80u8, 79, 83, 84]
}

/// `DELETE`.
spec fn delete_w() -> Seq<u8> {
    seq![68u8, 69, 76, 69, 84, 69]
}

/// `/containers`.
spec fn containers_w() -> Seq<u8> {
    seq![47u8, 99, 111, 110, 116, 97, 105, 110, 101, 114, 115]
}

/// `/networks/`.
spec fn networks_w() -> Seq<u8> {
    seq![47u8, 110, 101, 116, 119, 111, 114, 107, 115, 47]
}

/// `/connect`.
spec fn connect_w() -> Seq<u8> {
    seq![47u8, 99, 111, 110, 110, 101, 99, 116]
}

/// `/disconnect`.
spec fn disconnect_w() -> Seq<u8> {
    seq![47u8, 100, 105, 115, 99, 111, 110, 110, 101, 99, 116]
}

/// `/asagiri/stop`.
spec fn stop_w() -> Seq<u8> {
    seq![47u8, 97, 115, 97, 103, 105, 114, 105, 47, 115, 116, 111, 112]
}

/// `/asagiri/sleep`.
spec fn sleep_w() -> Seq<u8> {
    seq![47u8, 97, 115, 97, 103, 105, 114, 105, 47, 115, 108, 101, 101, 112]
}

/// `/asagiri/wake`.
spec fn wake_w() -> Seq<u8> {
    seq![47u8, 97, 115, 97, 103, 105, 114, 105, 47, 119, 97, 107, 101]
}

/// `p` occurs in `s` at position `i`.
spec fn at_spec(s: Seq<u8>, i: int, p: Seq<u8>) -> bool {
    0 <= i && i + p.len() <= s.len() && forall|k: int| 0 <= k < p.len() ==> #[trigger] s[i + k] == p[k]
}

spec fn occurs(s: Seq<u8>, p: Seq<u8>) -> bool {
    exists|i: int| #[trigger] at_spec(s, i, p)
}

spec fn ends(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() >= p.len() && at_spec(s, s.len() - p.len(), p)
}

spec fn same(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() == p.len() && at_spec(s, 0, p)
}

/// What can change published ports, by method and path.
spec fn port_affecting(m: Seq<u8>, path: Seq<u8>) -> bool {
    (same(m, post_w()) || same(m, delete_w())) && (
        occurs(path, containers_w())
        || (same(m, post_w()) && occurs(path, networks_w()) && (ends(path, connect_w()) || ends(path, disconnect_w())))
        || same(path, stop_w()) || same(path, sleep_w()) || same(path, wake_w())
    )
}

fn bytes_at(s: &[u8], at: usize, pat: &[u8]) -> (result: bool)
    ensures
        result == at_spec(s@, at as int, pat@),
{
/* EXECUTABLE_BODY:at */
}

/* EXECUTABLE_ITEMS:affects */

fn affects_ports(method: &[u8], path: &[u8], at: impl Fn(&[u8], usize, &[u8]) -> bool) -> (result: bool)
    requires
        forall|s: &[u8], i: usize, p: &[u8]| at.requires((s, i, p)),
        forall|s: &[u8], i: usize, p: &[u8], r: bool| at.ensures((s, i, p), r) ==> r == at_spec(s@, i as int, p@),
    ensures
        result == port_affecting(method@, path@),
        !same(method@, post_w()) && !same(method@, delete_w()) ==> !result,
        same(method@, delete_w()) && !occurs(path@, containers_w()) && !same(path@, stop_w()) && !same(path@, sleep_w()) && !same(path@, wake_w()) ==> !result,
{
/* EXECUTABLE_BODY:affects */
}

fn main() {
    let post: [u8; 4] = [80, 79, 83, 84];
    let delete: [u8; 6] = [68, 69, 76, 69, 84, 69];
    let get: [u8; 3] = [71, 69, 84];
    let create: [u8; 24] = [47, 118, 49, 46, 52, 55, 47, 99, 111, 110, 116, 97, 105, 110, 101, 114, 115, 47, 99, 114, 101, 97, 116, 101];
    let connect: [u8; 19] = [47, 110, 101, 116, 119, 111, 114, 107, 115, 47, 110, 47, 99, 111, 110, 110, 101, 99, 116];
    let disconnect: [u8; 22] = [47, 110, 101, 116, 119, 111, 114, 107, 115, 47, 110, 47, 100, 105, 115, 99, 111, 110, 110, 101, 99, 116];
    let stop: [u8; 13] = [47, 97, 115, 97, 103, 105, 114, 105, 47, 115, 116, 111, 112];
    let ping: [u8; 6] = [47, 95, 112, 105, 110, 103];
    let r = bytes_at(&ping, 1, &ping);
    assert(!r);
    let r = bytes_at(&ping, 0, &ping);
    assert(r);
    let r = bytes_at(&ping, 7, &get);
    assert(!r);
    // POST /v1.47/containers/create
    let r = affects_ports(&post, &create, bytes_at);
    assert(r) by {
        assert(same(post@, post_w()));
        assert(at_spec(create@, 6, containers_w()));
    }
    // DELETE on a container too
    let r = affects_ports(&delete, &create, bytes_at);
    assert(r) by {
        assert(same(delete@, delete_w()));
        assert(at_spec(create@, 6, containers_w()));
    }
    // GET never
    let r = affects_ports(&get, &create, bytes_at);
    assert(!r);
    // POST /networks/n/connect and /disconnect
    let r = affects_ports(&post, &connect, bytes_at);
    assert(r) by {
        assert(same(post@, post_w()));
        assert(at_spec(connect@, 0, networks_w()));
        assert(at_spec(connect@, 11, connect_w()));
    }
    let r = affects_ports(&post, &disconnect, bytes_at);
    assert(r) by {
        assert(same(post@, post_w()));
        assert(at_spec(disconnect@, 0, networks_w()));
        assert(at_spec(disconnect@, 11, disconnect_w()));
    }
    // POST /asagiri/stop
    let r = affects_ports(&post, &stop, bytes_at);
    assert(r) by {
        assert(same(post@, post_w()));
        assert(same(stop@, stop_w()));
    }
    // POST /_ping: too short for any word
    let r = affects_ports(&post, &ping, bytes_at);
    assert(!r) by {
        assert(!same(ping@, stop_w()));
        assert(!same(ping@, sleep_w()));
        assert(!same(ping@, wake_w()));
        assert(!ends(ping@, connect_w()));
        assert(!ends(ping@, disconnect_w()));
        assert forall|i: int| !(#[trigger] at_spec(ping@, i, containers_w())) by {}
    }
    // the method's case matters: "post" is not POST
    let lower: [u8; 4] = [112, 111, 115, 116];
    let r = affects_ports(&lower, &create, bytes_at);
    assert(!r) by {
        assert(lower@[0int + 0int] != post_w()[0]);
        assert(!at_spec(lower@, 0, post_w()));
        assert(!same(lower@, post_w()));
        assert(!same(lower@, delete_w()));
    }
}

}
