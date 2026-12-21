use vstd::prelude::*;

verus! {

// An ASCII letter or digit.
spec fn alnum(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z')
}

// A byte a container ID or name may hold: an ASCII letter or digit, `_`,
// `.` or `-`.
spec fn name_byte(b: u8) -> bool {
    alnum(b) || b == b'_' || b == b'.' || b == b'-'
}

// Where the name starts: after one leading `/`, if there is one.
spec fn leading_slash(value: Seq<u8>) -> usize {
    if value.len() > 0 && value[0] == b'/' { 1 } else { 0 }
}

// The value is a container ID or name a tool may use.
spec fn acceptable(value: Seq<u8>) -> bool {
    let start = leading_slash(value) as int;
    value.len() <= 128 && start < value.len() && alnum(value[start])
        && forall|i: int| start <= i < value.len() ==> name_byte(#[trigger] value[i])
}

fn container_start(value: &[u8]) -> (result: Option<usize>)
    ensures
        result == (if acceptable(value@) { Some(leading_slash(value@)) } else { None::<usize> }),
        value@.len() > 128 ==> result == None::<usize>,
        value@.len() == 0 ==> result == None::<usize>,
        match result {
            Some(start) => (start == 0 || start == 1) && start < value@.len()
                && (start == 1 <==> value@[0] == b'/')
                && alnum(value@[start as int])
                && forall|i: int| start <= i < value@.len() ==> #[trigger] value@[i] != b'/' && value@[i] != b'?'
                    && value@[i] != b'%' && value@[i] != b' ' && value@[i] < 0x80u8 && value@[i] >= 0x2du8,
            None => true,
        },
        (exists|i: int| leading_slash(value@) <= i < value@.len() && !name_byte(#[trigger] value@[i])) ==> result == None::<usize>,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let named: [u8; 8] = [b'/', b'w', b'e', b'b', b'-', b'1', b'.', b'2'];
    assert forall|i: int| 1 <= i < 8 implies name_byte(#[trigger] named@[i]) by {
        assert(1 <= i < 8);
    }
    let r = container_start(&named);
    assert(r == Some(1usize));
    let plain: [u8; 3] = [b'a', b'_', b'Z'];
    assert forall|i: int| 0 <= i < 3 implies name_byte(#[trigger] plain@[i]) by {
        assert(0 <= i < 3);
    }
    let r = container_start(&plain);
    assert(r == Some(0usize));
    let one: [u8; 1] = [b'9'];
    let r = container_start(&one);
    assert(r == Some(0usize));
    let empty: [u8; 0] = [];
    let r = container_start(&empty);
    assert(r == None::<usize>);
    let slash: [u8; 1] = [b'/'];
    let r = container_start(&slash);
    assert(r == None::<usize>);
    let two_slashes: [u8; 3] = [b'/', b'/', b'a'];
    let r = container_start(&two_slashes);
    assert(r == None::<usize>);
    let up: [u8; 4] = [b'.', b'.', b'/', b'a'];
    let r = container_start(&up);
    assert(r == None::<usize>);
    let dash: [u8; 2] = [b'-', b'a'];
    let r = container_start(&dash);
    assert(r == None::<usize>);
    let query: [u8; 4] = [b'i', b'd', b'?', b'f'];
    assert(!name_byte(query@[2]));
    let r = container_start(&query);
    assert(r == None::<usize>);
    let nested: [u8; 4] = [b'/', b'a', b'/', b'b'];
    assert(!name_byte(nested@[2]));
    let r = container_start(&nested);
    assert(r == None::<usize>);
    let header: [u8; 4] = [b'a', 0x0du8, 0x0au8, b'H'];
    assert(!name_byte(header@[1]));
    let r = container_start(&header);
    assert(r == None::<usize>);
    let high: [u8; 2] = [b'a', 0xc3u8];
    assert(!name_byte(high@[1]));
    let r = container_start(&high);
    assert(r == None::<usize>);
    let longest: [u8; 128] = [b'a'; 128];
    assert forall|i: int| 0 <= i < 128 implies name_byte(#[trigger] longest@[i]) by {
        assert(0 <= i < 128);
    }
    let r = container_start(&longest);
    assert(r == Some(0usize));
    let mut slashed: [u8; 128] = [b'a'; 128];
    slashed[0] = b'/';
    assert forall|i: int| 1 <= i < 128 implies name_byte(#[trigger] slashed@[i]) by {
        assert(1 <= i < 128);
    }
    let r = container_start(&slashed);
    assert(r == Some(1usize));
    let too_long: [u8; 129] = [b'a'; 129];
    let r = container_start(&too_long);
    assert(r == None::<usize>);
}

}
