use vstd::prelude::*;

verus! {

/// ASCII lowercase of one byte.
spec fn lower(b: u8) -> u8 {
    if 65 <= b <= 90 { (b + 32) as u8 } else { b }
}

/// A node byte as compared: a backslash read as a slash, then lowercased.
spec fn node_byte(b: u8) -> u8 {
    lower(if b == 92 { 47u8 } else { b })
}

/// `npipe://` in bytes.
spec fn npipe_prefix() -> Seq<u8> {
    seq![110u8, 112, 105, 112, 101, 58, 47, 47]
}

/// The endpoint starts with `npipe://` (lowercase, as buildx writes it).
spec fn is_npipe(endpoint: Seq<u8>) -> bool {
    endpoint.len() >= 8 && forall|i: int| 0 <= i < 8 ==> #[trigger] endpoint[i] == npipe_prefix()[i]
}

/// The pipe spelling relation: same length, and every byte equal after the node's
/// backslashes become slashes and both sides are ASCII-lowercased.
spec fn same_pipe(node: Seq<u8>, endpoint: Seq<u8>) -> bool {
    node.len() == endpoint.len()
        && forall|i: int| 0 <= i < node.len() ==> node_byte(#[trigger] node[i]) == lower(endpoint[i])
}

fn same_endpoint_bytes(node: &[u8], endpoint: &[u8]) -> (result: bool)
    ensures
        result == (node@ == endpoint@ || (is_npipe(endpoint@) && same_pipe(node@, endpoint@))),
        !is_npipe(endpoint@) ==> (result == (node@ == endpoint@)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // NPIPE://\\.\PIPE\Asagiri against npipe:////./pipe/asagiri
    let node: [u8; 24] = [78, 80, 73, 80, 69, 58, 47, 47, 92, 92, 46, 92, 80, 73, 80, 69, 92, 65, 115, 97, 103, 105, 114, 105];
    let local: [u8; 24] = [110, 112, 105, 112, 101, 58, 47, 47, 47, 47, 46, 47, 112, 105, 112, 101, 47, 97, 115, 97, 103, 105, 114, 105];
    let r = same_endpoint_bytes(&node, &local);
    assert(r);
    // npipe://\\.\pipe\docker_engine: a different pipe
    let docker: [u8; 30] = [110, 112, 105, 112, 101, 58, 47, 47, 92, 92, 46, 92, 112, 105, 112, 101, 92, 100, 111, 99, 107, 101, 114, 95, 101, 110, 103, 105, 110, 101];
    let r = same_endpoint_bytes(&docker, &local);
    assert(!r) by {
        assert(docker@ != local@) by { assert(docker@.len() != local@.len()); }
    }
    // unix:///other.sock against unix:///Other.sock: case counts off a pipe
    let other: [u8; 18] = [117, 110, 105, 120, 58, 47, 47, 47, 111, 116, 104, 101, 114, 46, 115, 111, 99, 107];
    let upper: [u8; 18] = [117, 110, 105, 120, 58, 47, 47, 47, 79, 116, 104, 101, 114, 46, 115, 111, 99, 107];
    let r = same_endpoint_bytes(&other, &upper);
    assert(!r) by {
        assert(upper@[0] != npipe_prefix()[0]);
        assert(other@ != upper@) by { assert(other@[8] != upper@[8]); }
    }
    // the exact same text always matches, also off a pipe
    let r = same_endpoint_bytes(&other, &other);
    assert(r);
    // NPIPE:// is not the pipe prefix of an endpoint: only an exact match counts
    let shout: [u8; 8] = [78, 80, 73, 80, 69, 58, 47, 47];
    let quiet: [u8; 8] = [110, 112, 105, 112, 101, 58, 47, 47];
    let r = same_endpoint_bytes(&quiet, &shout);
    assert(!r) by {
        assert(shout@[0] != npipe_prefix()[0]);
        assert(quiet@[0] != shout@[0]);
    }
    let empty: [u8; 0] = [];
    let r = same_endpoint_bytes(&empty, &empty);
    assert(r);
}

}
