use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn hex(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'f') || (b'A' <= b <= b'F')
}

// A short container id: at least 12 hexadecimal digits.
spec fn short_id(key: Seq<u8>) -> bool {
    key.len() >= 12 && forall|j: int| 0 <= j < key.len() ==> hex(#[trigger] key[j])
}

// The record keyed `key` belongs to the container with id `cid` and name `cname`.
spec fn stale(key: Seq<u8>, cid: Seq<u8>, cname: Seq<u8>) -> bool {
    (cid.len() > 0 && (key == cid || (short_id(key) && key.len() <= cid.len() && cid.subrange(0, key.len() as int) == key)))
        || (cname.len() > 0 && key == cname)
}

fn share_is_stale(key: &[u8], cid: &[u8], cname: &[u8]) -> (result: bool)
    ensures
        result == stale(key@, cid@, cname@),
        key@.len() < 12 ==> result == ((cid@.len() > 0 && key@ == cid@) || (cname@.len() > 0 && key@ == cname@)),
        key@.len() == 0 ==> !result,
        (cid@.len() == 0 && cname@.len() == 0) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "abcdef012345" is a short id of "abcdef0123456789".
    let short: [u8; 12] = [b'a', b'b', b'c', b'd', b'e', b'f', b'0', b'1', b'2', b'3', b'4', b'5'];
    let id: [u8; 16] = [b'a', b'b', b'c', b'd', b'e', b'f', b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9'];
    let none: [u8; 0] = [];
    assert(id@.subrange(0, 12) =~= short@);
    let r = share_is_stale(&short, &id, &none);
    assert(r);
    // Eleven digits are not enough.
    let eleven: [u8; 11] = [b'a', b'b', b'c', b'd', b'e', b'f', b'0', b'1', b'2', b'3', b'4'];
    assert(eleven@ != id@);
    let r = share_is_stale(&eleven, &id, &none);
    assert(!r);
    // Twelve bytes with a non-digit are a name, never a prefix.
    let named: [u8; 12] = [b'a', b'b', b'c', b'd', b'e', b'f', b'0', b'1', b'2', b'3', b'4', b'g'];
    let idg: [u8; 13] = [b'a', b'b', b'c', b'd', b'e', b'f', b'0', b'1', b'2', b'3', b'4', b'g', b'9'];
    assert(!hex(named@[11]));
    assert(named@.len() != idg@.len());
    let r = share_is_stale(&named, &idg, &none);
    assert(!r);
    // Upper-case digits count.
    let upper: [u8; 12] = [b'A', b'B', b'C', b'D', b'E', b'F', b'0', b'1', b'2', b'3', b'4', b'5'];
    let idu: [u8; 13] = [b'A', b'B', b'C', b'D', b'E', b'F', b'0', b'1', b'2', b'3', b'4', b'5', b'6'];
    assert(idu@.subrange(0, 12) =~= upper@);
    let r = share_is_stale(&upper, &idu, &none);
    assert(r);
    // The whole id, and the name.
    let a: [u8; 1] = [b'a'];
    let r = share_is_stale(&a, &a, &none);
    assert(r);
    let web: [u8; 3] = [b'w', b'e', b'b'];
    let r = share_is_stale(&web, &id, &web);
    assert(r);
    // A short key never matches an unrelated id by prefix, nor an empty name.
    let r = share_is_stale(&a, &id, &none);
    assert(a@ != id@);
    assert(!r);
    let r = share_is_stale(&none, &none, &none);
    assert(!r);
    // A longer key than the id is not its prefix.
    let r = share_is_stale(&id, &short, &none);
    assert(id@ != short@);
    assert(!r);
}

}
