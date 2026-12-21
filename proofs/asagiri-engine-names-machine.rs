use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    encode_utf8(s@)
}

/// `machine-` as bytes.
spec fn machine_prefix() -> Seq<u8> {
    seq![109u8, 97u8, 99u8, 104u8, 105u8, 110u8, 101u8, 45u8]
}

/// `machine-` followed by the label.
spec fn wanted(label: Seq<u8>) -> Seq<u8> {
    machine_prefix() + label
}

/// `k` is where the name starts once every leading `/` (47) is gone, as
/// `trim_start_matches('/')` leaves it.
spec fn after_slashes(name: Seq<u8>, k: int) -> bool {
    0 <= k <= name.len()
        && (forall|i: int| 0 <= i < k ==> name[i] == 47u8)
        && (k == name.len() || name[k] != 47u8)
}

fn names_machine(name: &str, label: &str) -> (result: bool)
    ensures
        forall|k: int| #[trigger] after_slashes(utf8(name), k) ==>
            (result <==> utf8(label).len() > 0 && utf8(name).subrange(k, utf8(name).len() as int) =~= wanted(utf8(label))),
        utf8(label).len() == 0 ==> !result,
        result ==> utf8(name).len() >= 8 + utf8(label).len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let plain = names_machine("machine-pmos", "pmos");
    proof {
        reveal_strlit("machine-pmos");
        reveal_strlit("pmos");
        is_ascii_chars_encode_utf8("machine-pmos"@);
        is_ascii_chars_encode_utf8("pmos"@);
        let n = utf8("machine-pmos");
        assert(n[0] == 109u8);
        assert(after_slashes(n, 0));
        assert(n.subrange(0, 12) =~= wanted(utf8("pmos")));
    }
    assert(plain);
    let slashed = names_machine("//machine-pmos", "pmos");
    proof {
        reveal_strlit("//machine-pmos");
        is_ascii_chars_encode_utf8("//machine-pmos"@);
        let n = utf8("//machine-pmos");
        assert(n[0] == 47u8 && n[1] == 47u8 && n[2] == 109u8);
        assert(after_slashes(n, 2));
        assert(n.subrange(2, 14) =~= wanted(utf8("pmos")));
    }
    assert(slashed);
    let other = names_machine("machine-other", "pmos");
    proof {
        reveal_strlit("machine-other");
        is_ascii_chars_encode_utf8("machine-other"@);
        let n = utf8("machine-other");
        assert(n[0] == 109u8);
        assert(after_slashes(n, 0));
        assert(n.subrange(0, 13).len() != wanted(utf8("pmos")).len());
    }
    assert(!other);
    let capital = names_machine("Machine-pmos", "pmos");
    proof {
        reveal_strlit("Machine-pmos");
        is_ascii_chars_encode_utf8("Machine-pmos"@);
        let n = utf8("Machine-pmos");
        assert(n[0] == 77u8);
        assert(after_slashes(n, 0));
        assert(n.subrange(0, 12)[0] != wanted(utf8("pmos"))[0]);
    }
    assert(!capital);
    let trailing = names_machine("machine-pmos ", "pmos");
    proof {
        reveal_strlit("machine-pmos ");
        is_ascii_chars_encode_utf8("machine-pmos "@);
        let n = utf8("machine-pmos ");
        assert(n[0] == 109u8);
        assert(after_slashes(n, 0));
        assert(n.subrange(0, 13).len() != wanted(utf8("pmos")).len());
    }
    assert(!trailing);
    let no_label = names_machine("machine-", "");
    proof {
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
    }
    assert(!no_label);
}

}
