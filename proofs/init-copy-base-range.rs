use vstd::prelude::*;

verus! {

// Nothing but slashes (and so also the empty path).
spec fn only_slashes(path: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < path.len() ==> #[trigger] path[i] == b'/'
}

// `start..end` is the last component: a nonempty run without slashes that
// starts at the beginning or after a slash and is followed only by slashes.
spec fn last_component(path: Seq<u8>, start: int, end: int) -> bool {
    &&& 0 <= start < end <= path.len()
    &&& forall|i: int| end <= i < path.len() ==> #[trigger] path[i] == b'/'
    &&& forall|i: int| start <= i < end ==> #[trigger] path[i] != b'/'
    &&& (start == 0 || path[start - 1] == b'/')
}

// There is at most one last component.
proof fn last_component_unique(path: Seq<u8>, s1: int, e1: int, s2: int, e2: int)
    requires
        last_component(path, s1, e1),
        last_component(path, s2, e2),
    ensures
        s1 == s2 && e1 == e2,
{
    if e1 < e2 {
        assert(path[e2 - 1] != b'/');
        assert(path[e2 - 1] == b'/');
    }
    if e2 < e1 {
        assert(path[e1 - 1] != b'/');
        assert(path[e1 - 1] == b'/');
    }
    if s1 < s2 {
        assert(path[s2 - 1] != b'/');
    }
    if s2 < s1 {
        assert(path[s1 - 1] != b'/');
    }
}

fn base_range(path: &[u8]) -> (result: Option<(usize, usize)>)
    ensures
        result is None == only_slashes(path@),
        match result {
            Some((start, end)) => last_component(path@, start as int, end as int),
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = base_range(&empty);
    assert(r == None::<(usize, usize)>);
    let root: [u8; 1] = [b'/'];
    let r = base_range(&root);
    assert(r == None::<(usize, usize)>);
    let twice: [u8; 2] = [b'/', b'/'];
    let r = base_range(&twice);
    assert(r == None::<(usize, usize)>);
    let dir: [u8; 6] = [b'/', b't', b'/', b'd', b'i', b'r'];
    let r = base_range(&dir);
    proof {
        assert(last_component(dir@, 3, 6));
        let (s, e) = r->Some_0;
        last_component_unique(dir@, s as int, e as int, 3, 6);
    }
    assert(r == Some((3usize, 6usize)));
    let trailing: [u8; 8] = [b'/', b't', b'/', b'd', b'i', b'r', b'/', b'/'];
    let r = base_range(&trailing);
    proof {
        assert(last_component(trailing@, 3, 6));
        let (s, e) = r->Some_0;
        last_component_unique(trailing@, s as int, e as int, 3, 6);
    }
    assert(r == Some((3usize, 6usize)));
    let relative: [u8; 3] = [b'd', b'i', b'r'];
    let r = base_range(&relative);
    proof {
        assert(last_component(relative@, 0, 3));
        let (s, e) = r->Some_0;
        last_component_unique(relative@, s as int, e as int, 0, 3);
    }
    assert(r == Some((0usize, 3usize)));
    let up: [u8; 4] = [b'/', b'.', b'.', b'/'];
    let r = base_range(&up);
    proof {
        assert(last_component(up@, 1, 3));
        let (s, e) = r->Some_0;
        last_component_unique(up@, s as int, e as int, 1, 3);
    }
    assert(r == Some((1usize, 3usize)));
}

}
