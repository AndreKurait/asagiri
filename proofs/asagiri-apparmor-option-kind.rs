use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

pub open spec fn unconfined_word() -> Seq<u8> {
    seq![b'u', b'n', b'c', b'o', b'n', b'f', b'i', b'n', b'e', b'd']
}

// A byte a profile name may hold: printable ASCII other than space.
pub open spec fn graphic(b: u8) -> bool {
    0x21 <= b && b <= 0x7e
}

pub open spec fn profile_name(v: Seq<u8>) -> bool {
    0 < v.len() && v.len() <= 255 && forall|i: int| 0 <= i < v.len() ==> graphic(#[trigger] v[i])
}

fn option_kind(value: &[u8]) -> (result: OptionKind)
    ensures
        (result == OptionKind::Default) == (value@.len() == 0),
        (result == OptionKind::Unconfined) == (value@ == unconfined_word()),
        (result == OptionKind::Named) == (value@ != unconfined_word() && profile_name(value@)),
        (result == OptionKind::Invalid) == (value@.len() != 0 && value@ != unconfined_word() && !profile_name(value@)),
        value@.len() > 255 ==> result == OptionKind::Invalid,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let k = option_kind(&empty);
    assert(k == OptionKind::Default);
    let unc: [u8; 10] = [b'u', b'n', b'c', b'o', b'n', b'f', b'i', b'n', b'e', b'd'];
    assert(unc@ == unconfined_word());
    let k = option_kind(&unc);
    assert(k == OptionKind::Unconfined);
    let mine: [u8; 4] = [b'm', b'i', b'n', b'e'];
    assert(mine@ != unconfined_word()) by { assert(mine@.len() != unconfined_word().len()); }
    assert(profile_name(mine@));
    let k = option_kind(&mine);
    assert(k == OptionKind::Named);
    let edges: [u8; 2] = [b'!', b'~'];
    assert(edges@ != unconfined_word()) by { assert(edges@.len() != unconfined_word().len()); }
    assert(profile_name(edges@));
    let k = option_kind(&edges);
    assert(k == OptionKind::Named);
    let space: [u8; 3] = [b'a', b' ', b'b'];
    assert(!graphic(space@[1]));
    let k = option_kind(&space);
    assert(k == OptionKind::Invalid);
    let tab: [u8; 3] = [b'a', 9u8, b'b'];
    assert(!graphic(tab@[1]));
    let k = option_kind(&tab);
    assert(k == OptionKind::Invalid);
    let del: [u8; 1] = [0x7fu8];
    assert(!graphic(del@[0]));
    let k = option_kind(&del);
    assert(k == OptionKind::Invalid);
    let accent: [u8; 2] = [0xc3u8, 0xa9u8];
    assert(!graphic(accent@[0]));
    let k = option_kind(&accent);
    assert(k == OptionKind::Invalid);
    let longest = [b'a'; 255];
    assert(longest@ != unconfined_word()) by { assert(longest@.len() != unconfined_word().len()); }
    assert(profile_name(longest@));
    let k = option_kind(&longest);
    assert(k == OptionKind::Named);
    let too_long = [b'a'; 256];
    let k = option_kind(&too_long);
    assert(k == OptionKind::Invalid);
}

}
