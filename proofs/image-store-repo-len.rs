use vstd::prelude::*;

verus! {

/// The name has an `@` somewhere.
spec fn has_at(s: Seq<u8>) -> bool {
    exists|i: int| 0 <= i < s.len() && s[i] == 64u8
}

/// A `/` comes somewhere after position `j`.
spec fn slash_after(s: Seq<u8>, j: int) -> bool {
    exists|k: int| j < k < s.len() && s[k] == 47u8
}

fn repo_len(name: &[u8]) -> (result: usize)
    ensures
        result <= name@.len(),
        forall|j: int| 0 <= j < result ==> name@[j] != 64u8,
        has_at(name@) ==> result < name@.len() && name@[result as int] == 64u8,
        !has_at(name@) && result < name@.len() ==> name@[result as int] == 58u8
            && forall|k: int| result < k < name@.len() ==> name@[k] != 58u8 && name@[k] != 47u8,
        !has_at(name@) && result == name@.len() ==> forall|j: int|
            0 <= j < name@.len() && name@[j] == 58u8 ==> slash_after(name@, j),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "alpine:latest" is alpine
    let tag: [u8; 13] = [97, 108, 112, 105, 110, 101, 58, 108, 97, 116, 101, 115, 116];
    let r = repo_len(&tag);
    assert(!has_at(tag@));
    assert(r == 6);
    // "localhost:5000/app:1" keeps the port
    let both: [u8; 20] = [108, 111, 99, 97, 108, 104, 111, 115, 116, 58, 53, 48, 48, 48, 47, 97, 112, 112, 58, 49];
    let r = repo_len(&both);
    assert(!has_at(both@));
    assert(r == 18);
    // "localhost:5000/app" is all repository
    let port: [u8; 18] = [108, 111, 99, 97, 108, 104, 111, 115, 116, 58, 53, 48, 48, 48, 47, 97, 112, 112];
    let r = repo_len(&port);
    assert(!has_at(port@));
    assert(slash_after(port@, 9));
    assert(r == 18);
    // a digest reference ends at the @
    let digest: [u8; 22] = [107, 105, 110, 100, 101, 115, 116, 47, 110, 111, 100, 101, 64, 115, 104, 97, 50, 53, 54, 58, 97, 98];
    let r = repo_len(&digest);
    assert(digest@[12] == 64u8);
    assert(has_at(digest@));
    assert(r == 12);
    // the first @ wins over every colon
    let tagged: [u8; 7] = [97, 58, 98, 64, 99, 58, 100];
    let r = repo_len(&tagged);
    assert(tagged@[3] == 64u8);
    assert(has_at(tagged@));
    assert(r == 3);
    // an empty tag is still a tag
    let bare: [u8; 2] = [97, 58];
    let r = repo_len(&bare);
    assert(r == 1);
    // no tag
    let plain: [u8; 6] = [97, 108, 112, 105, 110, 101];
    let r = repo_len(&plain);
    assert(r == 6);
    let empty: [u8; 0] = [];
    let r = repo_len(&empty);
    assert(r == 0);
}

}
