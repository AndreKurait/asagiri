use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn in_k8s_ranges(ip: [u8; 4]) -> (result: bool)
    ensures
        result == (ip[0] == 10 && (ip[1] == 42 || ip[1] == 43)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let service = in_k8s_ranges([10, 43, 42, 10]);
    assert(service);
    let pod = in_k8s_ranges([10, 42, 0, 17]);
    assert(pod);
    let pod_first = in_k8s_ranges([10, 42, 0, 0]);
    assert(pod_first);
    let service_last = in_k8s_ranges([10, 43, 255, 255]);
    assert(service_last);
    let below = in_k8s_ranges([10, 41, 255, 255]);
    assert(!below);
    let above = in_k8s_ranges([10, 44, 0, 1]);
    assert(!above);
    let other_first = in_k8s_ranges([11, 42, 0, 1]);
    assert(!other_first);
    let docker = in_k8s_ranges([172, 17, 0, 4]);
    assert(!docker);
    let loopback = in_k8s_ranges([127, 0, 0, 1]);
    assert(!loopback);
    let host = in_k8s_ranges([192, 168, 64, 1]);
    assert(!host);
    let zero = in_k8s_ranges([0, 0, 0, 0]);
    assert(!zero);
}

}
