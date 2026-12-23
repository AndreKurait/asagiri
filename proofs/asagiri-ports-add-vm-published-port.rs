use vstd::prelude::*;

verus! {

// The entry already published for a host port, after a binding with this
// host address: a wildcard widens it to 0.0.0.0; anything else leaves it.
spec fn upgraded(entry: ([u8; 4], u16, u16), host_ip: [u8; 4]) -> ([u8; 4], u16, u16) {
    (if host_ip == [0u8, 0u8, 0u8, 0u8] { [0u8, 0u8, 0u8, 0u8] } else { entry.0 }, entry.1, entry.2)
}

fn add_vm_published_port(out: &mut Vec<([u8; 4], u16, u16)>, host_ip: [u8; 4], container_port: u16, port: u16)
    ensures
        (forall|j: int| 0 <= j < old(out)@.len() ==> (#[trigger] old(out)@[j]).2 != port)
            ==> final(out)@ == old(out)@.push((host_ip, container_port, port)),
        forall|j: int| 0 <= j < old(out)@.len() && (#[trigger] old(out)@[j]).2 == port
            && (forall|k: int| 0 <= k < j ==> (#[trigger] old(out)@[k]).2 != port)
            ==> final(out)@ == old(out)@.update(j, upgraded(old(out)@[j], host_ip)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut out: Vec<([u8; 4], u16, u16)> = Vec::new();
    add_vm_published_port(&mut out, [127, 0, 0, 1], 80, 8080);
    assert(out@ =~= seq![([127u8, 0u8, 0u8, 1u8], 80u16, 8080u16)]);
    let ghost first = out@;
    assert(first[0].2 == 8080u16);
    add_vm_published_port(&mut out, [127, 0, 0, 1], 81, 8080);
    assert(out@ =~= seq![([127u8, 0u8, 0u8, 1u8], 80u16, 8080u16)]);
    let ghost kept = out@;
    assert(kept[0].2 == 8080u16);
    add_vm_published_port(&mut out, [0, 0, 0, 0], 82, 8080);
    assert(out@ =~= seq![([0u8, 0u8, 0u8, 0u8], 80u16, 8080u16)]);
    let ghost widened = out@;
    assert(widened[0].2 == 8080u16);
    add_vm_published_port(&mut out, [127, 0, 0, 1], 80, 8080);
    assert(out@ =~= seq![([0u8, 0u8, 0u8, 0u8], 80u16, 8080u16)]);
    let ghost stays = out@;
    assert(stays[0].2 != 8443u16);
    add_vm_published_port(&mut out, [0, 0, 0, 0], 443, 8443);
    assert(out@ =~= seq![([0u8, 0u8, 0u8, 0u8], 80u16, 8080u16), ([0u8, 0u8, 0u8, 0u8], 443u16, 8443u16)]);
    let ghost two = out@;
    assert(two[0].2 != 8443u16 && two[1].2 == 8443u16);
    add_vm_published_port(&mut out, [0, 0, 0, 0], 22, 8443);
    assert(out@ =~= seq![([0u8, 0u8, 0u8, 0u8], 80u16, 8080u16), ([0u8, 0u8, 0u8, 0u8], 443u16, 8443u16)]);

}

}
