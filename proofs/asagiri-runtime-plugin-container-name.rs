use vstd::prelude::*;

verus! {

// "asagiri-plugin-"
spec fn prefix() -> Seq<u8> {
    seq![97u8, 115u8, 97u8, 103u8, 105u8, 114u8, 105u8, 45u8, 112u8, 108u8, 117u8, 103u8, 105u8, 110u8, 45u8]
}

spec fn digit(b: u8) -> bool {
    b'0' <= b <= b'9'
}

// name == "asagiri-plugin-" ++ id ++ "-" ++ n, with n one or more digits.
spec fn container_name_of(name: Seq<u8>, id: Seq<u8>) -> bool {
    name.len() >= 15 + id.len() as int + 2
        && name.subrange(0, 15) == prefix()
        && name.subrange(15, 15 + id.len() as int) == id
        && name[15 + id.len() as int] == b'-'
        && forall|k: int| 15 + id.len() as int + 1 <= k < name.len() ==> digit(#[trigger] name[k])
}

/* EXECUTABLE_ITEMS */

fn is_plugin_container_name(name: &[u8], id: &[u8]) -> (result: bool)
    ensures
        result == container_name_of(name@, id@),
        result ==> name@ =~= prefix() + id@ + seq![b'-'] + name@.subrange(15 + id@.len() as int + 1, name@.len() as int),
        result ==> name@.len() > 15 + id@.len() as int + 1,
        (exists|k: int| 15 + id@.len() as int + 1 <= k < name@.len() && !digit(#[trigger] name@[k])) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // asagiri-plugin-x-7
    let seven: [u8; 18] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'p', b'l', b'u', b'g', b'i', b'n', b'-', b'x', b'-', b'7'];
    let x: [u8; 1] = [b'x'];
    proof {
        assert(seven@.subrange(0, 15) =~= prefix());
        assert(seven@.subrange(15, 16) =~= x@);
    }
    let ok = is_plugin_container_name(&seven, &x);
    assert(ok);

    // asagiri-plugin-x-extra-3 is plugin x-extra's, not x's.
    let extra: [u8; 24] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'p', b'l', b'u', b'g', b'i', b'n', b'-', b'x', b'-', b'e', b'x', b't', b'r', b'a', b'-', b'3'];
    assert(!digit(extra@[17]));
    let refused = is_plugin_container_name(&extra, &x);
    assert(!refused);
    let x_extra: [u8; 7] = [b'x', b'-', b'e', b'x', b't', b'r', b'a'];
    proof {
        assert(extra@.subrange(0, 15) =~= prefix());
        assert(extra@.subrange(15, 22) =~= x_extra@);
    }
    let ok = is_plugin_container_name(&extra, &x_extra);
    assert(ok);

    // asagiri-plugin-x- has no sequence number.
    let bare: [u8; 17] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'p', b'l', b'u', b'g', b'i', b'n', b'-', b'x', b'-'];
    let refused = is_plugin_container_name(&bare, &x);
    assert(!refused);

    // asagiri-plugin-y-7 is another plugin's.
    let other: [u8; 18] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'p', b'l', b'u', b'g', b'i', b'n', b'-', b'y', b'-', b'7'];
    assert(other@.subrange(15, 16) != x@) by { assert(other@.subrange(15, 16)[0] != x@[0]); }
    let refused = is_plugin_container_name(&other, &x);
    assert(!refused);

    // Asagiri-plugin-x-7: the prefix is exact.
    let upper: [u8; 18] = [b'A', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'p', b'l', b'u', b'g', b'i', b'n', b'-', b'x', b'-', b'7'];
    assert(upper@.subrange(0, 15) != prefix()) by { assert(upper@.subrange(0, 15)[0] != prefix()[0]); }
    let refused = is_plugin_container_name(&upper, &x);
    assert(!refused);

    // asagiri-plugin-x_7: a dash must separate the number.
    let under: [u8; 18] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'p', b'l', b'u', b'g', b'i', b'n', b'-', b'x', b'_', b'7'];
    let refused = is_plugin_container_name(&under, &x);
    assert(!refused);

    let empty: [u8; 0] = [];
    let refused = is_plugin_container_name(&empty, &x);
    assert(!refused);
}

}
