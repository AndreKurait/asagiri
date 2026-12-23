use vstd::prelude::*;

verus! {

/// A host byte: an ASCII letter or digit, or one of `. - :`.
spec fn host_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || b == b'.' || b == b'-' || b == b':'
}

/// A repository byte: a lowercase ASCII letter or digit, or one of `. _ - /`.
spec fn repo_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'z') || b == b'.' || b == b'_' || b == b'-' || b == b'/'
}

/// Bytes `i` and `i + 1` are both `.`.
spec fn dot_pair(s: Seq<u8>, i: int) -> bool {
    0 <= i && i + 1 < s.len() && s[i] == b'.' && s[i + 1] == b'.'
}

/// The name is host `s[..k]`, `/`, repository `s[k+1..]`, each as allowed.
/// (A host byte is never `/`, so `k` is the first `/`.)
spec fn split_ok(s: Seq<u8>, k: int) -> bool {
    &&& 0 < k
    &&& k + 1 < s.len()
    &&& s[k] == b'/'
    &&& forall|j: int| 0 <= j < k ==> host_byte(#[trigger] s[j])
    &&& s[k + 1] != b'-'
    &&& s[k + 1] != b'/'
    &&& forall|j: int| k < j < s.len() ==> repo_byte(#[trigger] s[j])
    &&& forall|j: int| k < j < s.len() ==> !(#[trigger] dot_pair(s, j))
}

fn registry_name_ok(name: &[u8]) -> (result: bool)
    ensures
        result == exists|k: int| #[trigger] split_ok(name@, k),
        (forall|j: int| 0 <= j < name@.len() ==> (#[trigger] name@[j]) != b'/') ==> !result,
        result ==> forall|j: int| 0 <= j < name@.len() ==> (#[trigger] name@[j]) != b'@' && name@[j] != b' ' && name@[j] != b'?' && name@[j] != b'#' && name@[j] != b'%' && name@[j] != b'&',
{
/* EXECUTABLE_BODY */
}

fn main() {
    // ghcr.io/o/r
    let good: [u8; 11] = [b'g', b'h', b'c', b'r', b'.', b'i', b'o', b'/', b'o', b'/', b'r'];
    assert(split_ok(good@, 7)) by {
        assert forall|j: int| 0 <= j < 7 implies host_byte(#[trigger] good@[j]) by { assert(0 <= j < 7); }
        assert forall|j: int| 7 < j < 11 implies repo_byte(#[trigger] good@[j]) by { assert(7 < j < 11); }
    }
    let ok = registry_name_ok(&good);
    assert(ok);
    // h:5/a.b
    let port: [u8; 7] = [b'h', b':', b'5', b'/', b'a', b'.', b'b'];
    assert(split_ok(port@, 3)) by {
        assert forall|j: int| 0 <= j < 3 implies host_byte(#[trigger] port@[j]) by { assert(0 <= j < 3); }
        assert forall|j: int| 3 < j < 7 implies repo_byte(#[trigger] port@[j]) by { assert(3 < j < 7); }
    }
    let ok = registry_name_ok(&port);
    assert(ok);
    // h/a
    let short: [u8; 3] = [b'h', b'/', b'a'];
    assert(split_ok(short@, 1));
    let ok = registry_name_ok(&short);
    assert(ok);
    // h/ : empty repository
    let empty_repo: [u8; 2] = [b'h', b'/'];
    let no = registry_name_ok(&empty_repo);
    assert(!no);
    // /a : empty host
    let empty_host: [u8; 2] = [b'/', b'a'];
    let no = registry_name_ok(&empty_host);
    assert(!no);
    // h/../x
    let up: [u8; 6] = [b'h', b'/', b'.', b'.', b'/', b'x'];
    assert(dot_pair(up@, 2));
    let no = registry_name_ok(&up);
    assert(!no);
    // h/a.. : a pair at the very end
    let tail: [u8; 5] = [b'h', b'/', b'a', b'.', b'.'];
    assert(dot_pair(tail@, 3));
    let no = registry_name_ok(&tail);
    assert(!no);
    // h/-o
    let dash: [u8; 4] = [b'h', b'/', b'-', b'o'];
    let no = registry_name_ok(&dash);
    assert(!no);
    // h//o
    let double: [u8; 4] = [b'h', b'/', b'/', b'o'];
    let no = registry_name_ok(&double);
    assert(!no);
    // h@e/x
    let at: [u8; 5] = [b'h', b'@', b'e', b'/', b'x'];
    assert(!host_byte(at@[1]));
    let no = registry_name_ok(&at);
    assert(!no);
    // h/a b
    let space: [u8; 5] = [b'h', b'/', b'a', b' ', b'b'];
    assert(!repo_byte(space@[3]));
    let no = registry_name_ok(&space);
    assert(!no);
    // h/A : uppercase repository
    let upper: [u8; 3] = [b'h', b'/', b'A'];
    assert(!repo_byte(upper@[2]));
    let no = registry_name_ok(&upper);
    assert(!no);
    // H/a : uppercase host is fine
    let host_upper: [u8; 3] = [b'H', b'/', b'a'];
    assert(split_ok(host_upper@, 1));
    let ok = registry_name_ok(&host_upper);
    assert(ok);
    // no slash
    let bare: [u8; 3] = [b'a', b'.', b'b'];
    let no = registry_name_ok(&bare);
    assert(!no);
    let empty: [u8; 0] = [];
    let no = registry_name_ok(&empty);
    assert(!no);
}

}
