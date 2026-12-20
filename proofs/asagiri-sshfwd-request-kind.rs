use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// What an agent request asks for, by its type byte: 11 lists the keys, 13
// asks for a signature, and anything else (adding, removing, locking,
// extensions, replies, unknown types) or a request without a type byte is
// neither. Both the key-file agent (answer) and the filter in front of the
// user's own agent (filter) act on this and only this.
spec fn kind_of(req: Seq<u8>) -> Kind {
    if req.len() == 0 {
        Kind::Other
    } else if req[0] == 11u8 {
        Kind::Identities
    } else if req[0] == 13u8 {
        Kind::Sign
    } else {
        Kind::Other
    }
}

fn request_kind(req: &[u8]) -> (result: Kind)
    ensures
        result == kind_of(req@),
        result == Kind::Identities <==> (req@.len() > 0 && req@[0] == 11u8),
        result == Kind::Sign <==> (req@.len() > 0 && req@[0] == 13u8),
        req@.len() == 0 ==> result == Kind::Other,
        result != Kind::Other ==> req@.len() >= 1,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let k = request_kind(&empty);
    assert(k == Kind::Other);
    let list: [u8; 1] = [11];
    let k = request_kind(&list);
    assert(k == Kind::Identities);
    let sign: [u8; 5] = [13, 0, 0, 0, 0];
    let k = request_kind(&sign);
    assert(k == Kind::Sign);
    let remove_all: [u8; 1] = [19];
    let k = request_kind(&remove_all);
    assert(k == Kind::Other);
    let add: [u8; 5] = [17, 0, 0, 0, 5];
    let k = request_kind(&add);
    assert(k == Kind::Other);
    let lock: [u8; 1] = [22];
    let k = request_kind(&lock);
    assert(k == Kind::Other);
    let extension: [u8; 1] = [27];
    let k = request_kind(&extension);
    assert(k == Kind::Other);
    let answer: [u8; 1] = [12];
    let k = request_kind(&answer);
    assert(k == Kind::Other);
    let low: [u8; 1] = [0];
    let k = request_kind(&low);
    assert(k == Kind::Other);
    let high: [u8; 1] = [255];
    let k = request_kind(&high);
    assert(k == Kind::Other);
}

}
