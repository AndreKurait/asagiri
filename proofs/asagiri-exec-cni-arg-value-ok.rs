use vstd::prelude::*;

verus! {

// The bytes that may not appear in a CNI_ARGS value.
spec fn forbidden(b: u8) -> bool {
    b == 59 || b == 61 || b == 0 || b == 13 || b == 10
}

fn cni_arg_value_ok(v: &[u8]) -> (ok: bool)
    ensures
        ok == (forall|i: int| 0 <= i < v@.len() ==> !forbidden(#[trigger] v@[i])),
        !ok ==> exists|i: int| 0 <= i < v@.len() && forbidden(#[trigger] v@[i]),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = cni_arg_value_ok(&empty);
    assert(r);
    // kube-system
    let r = cni_arg_value_ok(&[107u8, 117, 98, 101, 45, 115, 121, 115, 116, 101, 109]);
    assert(r);
    // a;K8S_POD_NAME=x would inject a pair.
    let r = cni_arg_value_ok(&[97u8, 59, 75]);
    assert(!r) by { assert(forbidden(59u8)); };
    let r = cni_arg_value_ok(&[97u8, 61]);
    assert(!r) by { assert([97u8, 61]@[1] == 61u8); };
    let r = cni_arg_value_ok(&[0u8]);
    assert(!r) by { assert([0u8]@[0] == 0u8); };
    let r = cni_arg_value_ok(&[97u8, 13]);
    assert(!r) by { assert([97u8, 13]@[1] == 13u8); };
    let r = cni_arg_value_ok(&[10u8, 97]);
    assert(!r) by { assert([10u8, 97]@[0] == 10u8); };
    // Neighbours of the forbidden bytes are fine: : < > TAB VT SOH.
    let r = cni_arg_value_ok(&[58u8, 60, 62, 9, 11, 1, 14, 0xffu8]);
    assert(r);
}

}
