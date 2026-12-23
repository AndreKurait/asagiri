use vstd::prelude::*;

verus! {

// The first index at or after `from` holding byte `b`, or the length when none does.
spec fn first(s: Seq<u8>, b: u8, from: int) -> int
    decreases s.len() - from,
{
    if from < 0 || from >= s.len() {
        s.len() as int
    } else if s[from] == b {
        from
    } else {
        first(s, b, from + 1)
    }
}

// `p` starts with `tag`, followed by nothing, a dot or an ASCII digit.
spec fn tagged(p: Seq<u8>, tag: Seq<u8>) -> bool {
    tag.len() <= p.len() && p.subrange(0, tag.len() as int) =~= tag && (p.len() == tag.len()
        || p[tag.len() as int] == b'.' || (b'0' <= p[tag.len() as int] && p[tag.len() as int] <= b'9'))
}

// The pre-release text: after the first `-`, up to the first `+` after it.
spec fn pre_release(s: Seq<u8>) -> Seq<u8> {
    let dash = first(s, b'-', 0);
    s.subrange(dash + 1, first(s, b'+', dash + 1))
}

spec fn test_build(s: Seq<u8>) -> bool {
    first(s, b'-', 0) < s.len() && (tagged(pre_release(s), seq![b'd', b'e', b'v']) || tagged(
        pre_release(s),
        seq![b'r', b'c'],
    ))
}

fn test_build_bytes(version: &[u8]) -> (result: bool)
    ensures
        result == test_build(version@),
        result ==> exists|d: int| 0 <= d < version@.len() && version@[d] == b'-',
        (forall|d: int| 0 <= d < version@.len() ==> version@[d] != b'-') ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let rc: [u8; 12] = [b'0', b'.', b'3', b'.', b'1', b'-', b'r', b'c', b'.', b'4', b'2', b'+'];
    let r = test_build_bytes(&rc);
    assert(r) by {
        reveal_with_fuel(first, 7);
        assert(pre_release(rc@) =~= seq![b'r', b'c', b'.', b'4', b'2']);
    }
    let rc1: [u8; 9] = [b'0', b'.', b'3', b'.', b'1', b'-', b'r', b'c', b'1'];
    let r = test_build_bytes(&rc1);
    assert(r) by {
        reveal_with_fuel(first, 7);
        assert(pre_release(rc1@) =~= seq![b'r', b'c', b'1']);
    }
    let bare: [u8; 8] = [b'v', b'0', b'.', b'1', b'-', b'r', b'c', b'+'];
    let r = test_build_bytes(&bare);
    assert(r) by {
        reveal_with_fuel(first, 7);
        assert(pre_release(bare@) =~= seq![b'r', b'c']);
    }
    let dev: [u8; 4] = [b'0', b'-', b'd', b'e'];
    let r = test_build_bytes(&dev);
    assert(!r) by {
        reveal_with_fuel(first, 5);
        assert(pre_release(dev@) =~= seq![b'd', b'e']);
    }
    let dev_build: [u8; 8] = [b'0', b'.', b'0', b'-', b'd', b'e', b'v', b'.'];
    let r = test_build_bytes(&dev_build);
    assert(r) by {
        reveal_with_fuel(first, 9);
        assert(pre_release(dev_build@) =~= seq![b'd', b'e', b'v', b'.']);
    }
    let alpha: [u8; 7] = [b'1', b'-', b'a', b'l', b'p', b'h', b'a'];
    let r = test_build_bytes(&alpha);
    assert(!r) by {
        reveal_with_fuel(first, 8);
        assert(pre_release(alpha@) =~= seq![b'a', b'l', b'p', b'h', b'a']);
    }
    let feature: [u8; 5] = [b'1', b'-', b'r', b'c', b'f'];
    let r = test_build_bytes(&feature);
    assert(!r) by {
        reveal_with_fuel(first, 6);
        assert(pre_release(feature@) =~= seq![b'r', b'c', b'f']);
    }
    let release: [u8; 3] = [b'0', b'.', b'1'];
    let r = test_build_bytes(&release);
    assert(!r) by {
        reveal_with_fuel(first, 4);
    }
    let empty: [u8; 0] = [];
    let r = test_build_bytes(&empty);
    assert(!r);
}

}
