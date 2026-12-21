use vstd::prelude::*;

verus! {

// A path component ending in `.service` ends at e: e is the end of the path
// or a `/`, and the eight bytes before it are `.service` (they hold no `/`,
// so they lie inside that one component).
spec fn unit_end_at(s: Seq<u8>, e: int) -> bool {
    &&& 8 <= e <= s.len()
    &&& e == s.len() || s[e] == b'/'
    &&& s[e - 8] == b'.' && s[e - 7] == b's' && s[e - 6] == b'e' && s[e - 5] == b'r'
    &&& s[e - 4] == b'v' && s[e - 3] == b'i' && s[e - 2] == b'c' && s[e - 1] == b'e'
}

fn unit_end(path: &[u8]) -> (result: usize)
    ensures
        result <= path@.len(),
        result < path@.len() ==> unit_end_at(path@, result as int),
        forall|e: int| result < e <= path@.len() ==> !unit_end_at(path@, e),
        forall|e: int| unit_end_at(path@, e) ==> e <= result && unit_end_at(path@, result as int),
        (forall|e: int| 0 <= e <= path@.len() ==> !unit_end_at(path@, e)) ==> result == path@.len(),
        result < path@.len() ==> path@[result as int] == b'/',
{
/* EXECUTABLE_BODY */
}

fn witness_service() {
    let service: [u8; 29] = [b'/', b's', b'y', b's', b't', b'e', b'm', b'.', b's', b'l', b'i', b'c', b'e', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b's', b'e', b'r', b'v', b'i', b'c', b'e'];
    let cut = unit_end(&service);
    proof {
        assert(unit_end_at(service@, 29));
    }
    assert(cut == 29usize);
}

fn witness_child() {
    let child: [u8; 42] = [b'/', b's', b'y', b's', b't', b'e', b'm', b'.', b's', b'l', b'i', b'c', b'e', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b's', b'e', b'r', b'v', b'i', b'c', b'e', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'h', b'o', b's', b't'];
    let cut = unit_end(&child);
    proof {
        assert(unit_end_at(child@, 29));
        assert(!unit_end_at(child@, 30));
        assert(!unit_end_at(child@, 31));
        assert(!unit_end_at(child@, 32));
        assert(!unit_end_at(child@, 33));
        assert(!unit_end_at(child@, 34));
        assert(!unit_end_at(child@, 35));
        assert(!unit_end_at(child@, 36));
        assert(!unit_end_at(child@, 37));
        assert(!unit_end_at(child@, 38));
        assert(!unit_end_at(child@, 39));
        assert(!unit_end_at(child@, 40));
        assert(!unit_end_at(child@, 41));
        assert(!unit_end_at(child@, 42));
    }
    proof {
        assert forall|e: int| 29 < e <= 42 implies !unit_end_at(child@, e) by {
            assert(e == 30 || e == 31 || e == 32 || e == 33 || e == 34 || e == 35 || e == 36 || e == 37 || e == 38 || e == 39 || e == 40 || e == 41 || e == 42);
        }
    }
    assert(cut == 29usize);
}

fn witness_scope() {
    let scope: [u8; 19] = [b'/', b'u', b's', b'e', b'r', b'.', b's', b'l', b'i', b'c', b'e', b'/', b'x', b'.', b's', b'c', b'o', b'p', b'e'];
    let cut = unit_end(&scope);
    assert(cut == 19usize);
}

fn witness_services() {
    let services: [u8; 32] = [b'/', b's', b'y', b's', b't', b'e', b'm', b'.', b's', b'l', b'i', b'c', b'e', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b's', b'e', b'r', b'v', b'i', b'c', b'e', b's', b'-', b'x'];
    let cut = unit_end(&services);
    assert(cut == 32usize);
}

fn witness_empty() {
    let empty: [u8; 0] = [];
    let cut = unit_end(&empty);
    assert(cut == 0usize);
}

fn witness_bare() {
    let bare: [u8; 8] = [b'.', b's', b'e', b'r', b'v', b'i', b'c', b'e'];
    let cut = unit_end(&bare);
    proof {
        assert(unit_end_at(bare@, 8));
    }
    assert(cut == 8usize);
}

fn witness_deepest() {
    let deepest: [u8; 21] = [b'a', b'.', b's', b'e', b'r', b'v', b'i', b'c', b'e', b'/', b'b', b'.', b's', b'e', b'r', b'v', b'i', b'c', b'e', b'/', b'c'];
    let cut = unit_end(&deepest);
    proof {
        assert(unit_end_at(deepest@, 19));
        assert(!unit_end_at(deepest@, 20));
        assert(!unit_end_at(deepest@, 21));
    }
    proof {
        assert forall|e: int| 19 < e <= 21 implies !unit_end_at(deepest@, e) by {
            assert(e == 20 || e == 21);
        }
    }
    assert(cut == 19usize);
}

fn witness_short() {
    let short: [u8; 7] = [b's', b'e', b'r', b'v', b'i', b'c', b'e'];
    let cut = unit_end(&short);
    assert(cut == 7usize);
}

fn main() {
    let root = [b'/'];
    let cut = unit_end(&root);
    assert(cut == 1usize);
    witness_service();
    witness_child();
    witness_scope();
    witness_services();
    witness_empty();
    witness_bare();
    witness_deepest();
    witness_short();
}

}
