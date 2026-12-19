use vstd::prelude::*;

verus! {

// A byte an installer name may hold: an ASCII letter or digit, '.', '_' or '-'.
spec fn name_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || b == b'.' || b == b'_' || b == b'-'
}

// `s` starts with "Asagiri-".
spec fn starts_asagiri(s: Seq<u8>) -> bool {
    s.len() >= 8 && s[0] == b'A' && s[1] == b's' && s[2] == b'a' && s[3] == b'g' && s[4] == b'i' && s[5] == b'r'
        && s[6] == b'i' && s[7] == b'-'
}

// `s` ends with ".msi".
spec fn ends_msi(s: Seq<u8>) -> bool {
    s.len() >= 4 && s[s.len() - 4] == b'.' && s[s.len() - 3] == b'm' && s[s.len() - 2] == b's' && s[s.len() - 1] == b'i'
}

// `s` contains ".." somewhere.
spec fn has_dot_dot(s: Seq<u8>) -> bool {
    exists|i: int| 0 < i < s.len() && s[i - 1] == b'.' && #[trigger] s[i] == b'.'
}

// The production rule as written before the byte loop: 4 < len <= 128,
// starts_with("Asagiri-"), ends_with(".msi"), !contains(".."), and every byte allowed.
spec fn valid_name(s: Seq<u8>) -> bool {
    4 < s.len() <= 128 && starts_asagiri(s) && ends_msi(s) && !has_dot_dot(s)
        && forall|i: int| 0 <= i < s.len() ==> name_byte(#[trigger] s[i])
}

fn valid_msi_name(name: &[u8]) -> (result: bool)
    ensures
        result == valid_name(name@),
        name@.len() > 128 ==> !result,
        !starts_asagiri(name@) ==> !result,
        !ends_msi(name@) ==> !result,
        has_dot_dot(name@) ==> !result,
        (exists|i: int| 0 <= i < name@.len() && !name_byte(#[trigger] name@[i])) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Asagiri-0.9.5-x86_64.msi
    let good: [u8; 24] = [b'A', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'0', b'.', b'9', b'.', b'5', b'-', b'x', b'8',
        b'6', b'_', b'6', b'4', b'.', b'm', b's', b'i'];
    assert forall|i: int| 0 <= i < 24 implies name_byte(#[trigger] good@[i]) by {
        assert(0 <= i < 24);
    }
    assert(!has_dot_dot(good@)) by {
        assert forall|i: int| 0 < i < 24 implies !(good@[i - 1] == b'.' && #[trigger] good@[i] == b'.') by {
            assert(0 < i < 24);
        }
    }
    let ok = valid_msi_name(&good);
    assert(ok);
    // Asagiri-.msi: the version part may be empty.
    let shortest: [u8; 12] = [b'A', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'.', b'm', b's', b'i'];
    assert forall|i: int| 0 <= i < 12 implies name_byte(#[trigger] shortest@[i]) by {
        assert(0 <= i < 12);
    }
    assert(!has_dot_dot(shortest@)) by {
        assert forall|i: int| 0 < i < 12 implies !(shortest@[i - 1] == b'.' && #[trigger] shortest@[i] == b'.') by {
            assert(0 < i < 12);
        }
    }
    let ok = valid_msi_name(&shortest);
    assert(ok);
    // Asagiri-..msi
    let dots: [u8; 13] = [b'A', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'.', b'.', b'm', b's', b'i'];
    assert(dots@[8] == b'.' && dots@[9] == b'.');
    assert(has_dot_dot(dots@));
    let refused = valid_msi_name(&dots);
    assert(!refused);
    // setup.msi
    let setup: [u8; 9] = [b's', b'e', b't', b'u', b'p', b'.', b'm', b's', b'i'];
    let refused = valid_msi_name(&setup);
    assert(!refused);
    // Asagiri-1.exe
    let exe: [u8; 13] = [b'A', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'1', b'.', b'e', b'x', b'e'];
    let refused = valid_msi_name(&exe);
    assert(!refused);
    // Asagiri-a/b.msi and Asagiri-a:b.msi
    let slash: [u8; 15] = [b'A', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'a', b'/', b'b', b'.', b'm', b's', b'i'];
    assert(!name_byte(slash@[9]));
    let refused = valid_msi_name(&slash);
    assert(!refused);
    let colon: [u8; 15] = [b'A', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'a', b':', b'b', b'.', b'm', b's', b'i'];
    assert(!name_byte(colon@[9]));
    let refused = valid_msi_name(&colon);
    assert(!refused);
    // asagiri-1.msi: the case matters.
    let lower: [u8; 13] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'1', b'.', b'm', b's', b'i'];
    let refused = valid_msi_name(&lower);
    assert(!refused);
    // Asagiri-: too short to end in .msi.
    let bare: [u8; 8] = [b'A', b's', b'a', b'g', b'i', b'r', b'i', b'-'];
    let refused = valid_msi_name(&bare);
    assert(!refused);
    let empty: [u8; 0] = [];
    let refused = valid_msi_name(&empty);
    assert(!refused);
}

}
