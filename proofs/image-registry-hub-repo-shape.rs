use vstd::prelude::*;

verus! {

// A byte a segment may start and end with: a lowercase ASCII letter or a digit.
spec fn word_byte(b: u8) -> bool {
    (b'a' <= b <= b'z') || (b'0' <= b <= b'9')
}

// A byte a segment may hold: a word byte, '.', '_' or '-'.
spec fn seg_byte(b: u8) -> bool {
    word_byte(b) || b == b'.' || b == b'_' || b == b'-'
}

// A bare repository name: one segment of 1 to 255 bytes.
spec fn bare(s: Seq<u8>) -> bool {
    &&& 1 <= s.len() <= 255
    &&& word_byte(s[0])
    &&& word_byte(s[s.len() - 1])
    &&& forall|i: int| 0 <= i < s.len() ==> seg_byte(#[trigger] s[i])
}

// `namespace/name`, 1 to 255 bytes in all, split by the '/' at k: both
// segments are nonempty, start and end with a word byte, and every byte but
// the '/' is a segment byte.
spec fn namespaced_at(s: Seq<u8>, k: int) -> bool {
    &&& 1 <= s.len() <= 255
    &&& 0 < k < s.len() - 1
    &&& s[k] == b'/'
    &&& word_byte(s[0])
    &&& word_byte(s[k - 1])
    &&& word_byte(s[k + 1])
    &&& word_byte(s[s.len() - 1])
    &&& forall|i: int| 0 <= i < s.len() && i != k ==> seg_byte(#[trigger] s[i])
}

fn hub_repo_shape(repo: &[u8]) -> (result: Option<bool>)
    ensures
        (result == Some(false)) == bare(repo@),
        (result == Some(true)) == (exists|k: int| namespaced_at(repo@, k)),
        (result == None::<bool>) == (!bare(repo@) && !(exists|k: int| namespaced_at(repo@, k))),
        result is Some ==> 1 <= repo@.len() <= 255,
        result is Some ==> forall|i: int| 0 <= i < repo@.len() ==> #[trigger] repo@[i] != b'?' && repo@[i] != b'#' && repo@[i] != b'%' && repo@[i] != b' ' && repo@[i] < 0x80,
        result is Some ==> forall|i: int| 0 <= i < repo@.len() - 1 ==> !(#[trigger] repo@[i] == b'.' && repo@[i + 1] == b'/') && !(repo@[i] == b'/' && repo@[i + 1] == b'.'),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let name: [u8; 8] = [b'p', b'o', b's', b't', b'g', b'r', b'e', b's'];
    let shape = hub_repo_shape(&name);
    assert(shape == Some(false));
    let one: [u8; 1] = [b'a'];
    let shape = hub_repo_shape(&one);
    assert(shape == Some(false));
    let ns: [u8; 3] = [b'a', b'/', b'b'];
    let shape = hub_repo_shape(&ns);
    assert(namespaced_at(ns@, 1));
    assert(shape == Some(true));
    let inner: [u8; 7] = [b'm', b'_', b'o', b'/', b'a', b'.', b'1'];
    let shape = hub_repo_shape(&inner);
    assert(namespaced_at(inner@, 3));
    assert(shape == Some(true));
    let longest = [b'x'; 255];
    let shape = hub_repo_shape(&longest);
    assert(shape == Some(false));
    let too_long = [b'x'; 256];
    let shape = hub_repo_shape(&too_long);
    assert(shape == None::<bool>);
    let empty: [u8; 0] = [];
    let shape = hub_repo_shape(&empty);
    assert(shape == None::<bool>);
    let three: [u8; 5] = [b'a', b'/', b'b', b'/', b'c'];
    let three_s: &[u8] = &three;
    assert(three_s@[1] == b'/' && three_s@[3] == b'/');
    assert(!seg_byte(three_s@[1]) && !seg_byte(three_s@[3]));
    assert(forall|k: int| !namespaced_at(three_s@, k));
    let shape = hub_repo_shape(three_s);
    assert(shape == None::<bool>);
    let lead: [u8; 2] = [b'/', b'a'];
    let lead_s: &[u8] = &lead;
    assert(lead_s@[0] == b'/');
    assert(!word_byte(lead_s@[0]));
    assert(!bare(lead_s@));
    assert(forall|k: int| !namespaced_at(lead_s@, k));
    let shape = hub_repo_shape(lead_s);
    assert(shape == None::<bool>);
    let trail: [u8; 2] = [b'a', b'/'];
    let trail_s: &[u8] = &trail;
    assert(trail_s@[1] == b'/');
    assert(!word_byte(trail_s@[1]));
    assert(forall|k: int| !namespaced_at(trail_s@, k));
    let shape = hub_repo_shape(trail_s);
    assert(shape == None::<bool>);
    let double: [u8; 4] = [b'a', b'/', b'/', b'b'];
    let double_s: &[u8] = &double;
    assert(double_s@[1] == b'/' && double_s@[2] == b'/');
    assert(!seg_byte(double_s@[1]) && !seg_byte(double_s@[2]));
    assert(forall|k: int| !namespaced_at(double_s@, k));
    let shape = hub_repo_shape(double_s);
    assert(shape == None::<bool>);
    let dots: [u8; 2] = [b'.', b'.'];
    let dots_s: &[u8] = &dots;
    assert(dots_s@[0] == b'.');
    assert(!word_byte(dots_s@[0]));
    assert(forall|k: int| !namespaced_at(dots_s@, k));
    let shape = hub_repo_shape(dots_s);
    assert(shape == None::<bool>);
    let up: [u8; 4] = [b'a', b'/', b'.', b'.'];
    let up_s: &[u8] = &up;
    assert(up_s@[3] == b'.' && up_s@[1] == b'/');
    assert(!word_byte(up_s@[3]));
    assert(forall|k: int| !namespaced_at(up_s@, k));
    let shape = hub_repo_shape(up_s);
    assert(shape == None::<bool>);
    let query: [u8; 3] = [b'a', b'?', b'b'];
    let query_s: &[u8] = &query;
    assert(query_s@[1] == b'?' && !seg_byte(query_s@[1]));
    assert(forall|k: int| !namespaced_at(query_s@, k));
    let shape = hub_repo_shape(query_s);
    assert(shape == None::<bool>);
    let upper: [u8; 1] = [b'A'];
    let upper_s: &[u8] = &upper;
    assert(upper_s@[0] == b'A');
    assert(!seg_byte(upper_s@[0]));
    assert(forall|k: int| !namespaced_at(upper_s@, k));
    let shape = hub_repo_shape(upper_s);
    assert(shape == None::<bool>);
    let space: [u8; 3] = [b'a', b' ', b'b'];
    let space_s: &[u8] = &space;
    assert(space_s@[1] == b' ' && !seg_byte(space_s@[1]));
    assert(forall|k: int| !namespaced_at(space_s@, k));
    let shape = hub_repo_shape(space_s);
    assert(shape == None::<bool>);
}

}
