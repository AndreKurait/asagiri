use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/// The UTF-8 bytes of the mode begin with `container:`.
spec fn starts_with_container(b: Seq<u8>) -> bool {
    b.len() >= 10 && b[0] == 0x63u8 && b[1] == 0x6fu8 && b[2] == 0x6eu8 && b[3] == 0x74u8 && b[4] == 0x61u8
        && b[5] == 0x69u8 && b[6] == 0x6eu8 && b[7] == 0x65u8 && b[8] == 0x72u8 && b[9] == 0x3au8
}

/// A mode with no host forwards of its own: `none` or `container:<id>`.
spec fn no_forwards(mode: Seq<char>) -> bool {
    mode == "none"@ || starts_with_container(encode_utf8(mode))
}

/// 0.0.0.0.
spec fn unspecified(ip: [u8; 4]) -> bool {
    ip[0] == 0 && ip[1] == 0 && ip[2] == 0 && ip[3] == 0
}

fn port_forward_target_for(network_mode: &str, ip: Option<[u8; 4]>, internal: bool, host_shares_netns: bool) -> (result: Option<[u8; 4]>)
    ensures
        no_forwards(network_mode@) ==> result is None,
        !no_forwards(network_mode@) && network_mode@ == "host"@ && host_shares_netns ==> result is None,
        !no_forwards(network_mode@) && network_mode@ == "host"@ && !host_shares_netns ==> (result matches Some(a) && a[0] == 127 && a[1] == 0 && a[2] == 0 && a[3] == 1),
        !no_forwards(network_mode@) && network_mode@ != "host"@ && internal ==> result is None,
        !no_forwards(network_mode@) && network_mode@ != "host"@ && !internal ==> result == (match ip {
            Some(a) => if unspecified(a) { None } else { Some(a) },
            None => None,
        }),
        result matches Some(a) ==> !unspecified(a),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("host");
        reveal_strlit("none");
        reveal_strlit("bridge");
        is_ascii_chars_encode_utf8("bridge"@);
        reveal_strlit("app-net");
        is_ascii_chars_encode_utf8("app-net"@);
        reveal_strlit("container:abc");
        is_ascii_chars_encode_utf8("container:abc"@);
        reveal_strlit("container");
        is_ascii_chars_encode_utf8("container"@);
        is_ascii_chars_encode_utf8("host"@);
    }
    let zero: [u8; 4] = [0, 0, 0, 0];
    let bridge_ip: [u8; 4] = [172, 17, 0, 2];
    let user_ip: [u8; 4] = [10, 88, 0, 3];
    let linux_host = port_forward_target_for("host", None, false, true);
    assert(linux_host is None);
    let linux_host_zero = port_forward_target_for("host", Some(zero), false, true);
    assert(linux_host_zero is None);
    let mac_host = port_forward_target_for("host", None, false, false);
    assert(mac_host matches Some(a) && a[0] == 127 && a[1] == 0 && a[2] == 0 && a[3] == 1);
    let mac_host_zero = port_forward_target_for("host", Some(zero), true, false);
    assert(mac_host_zero matches Some(a) && a[0] == 127 && a[1] == 0 && a[2] == 0 && a[3] == 1);
    let bridge = port_forward_target_for("bridge", Some(bridge_ip), false, true);
    assert(bridge == Some(bridge_ip));
    let user = port_forward_target_for("app-net", Some(user_ip), false, false);
    assert(user == Some(user_ip));
    let internal = port_forward_target_for("app-net", Some(user_ip), true, false);
    assert(internal is None);
    let no_ip = port_forward_target_for("bridge", None, false, false);
    assert(no_ip is None);
    let unspecified_ip = port_forward_target_for("bridge", Some(zero), false, true);
    assert(unspecified_ip is None);
    let none = port_forward_target_for("none", Some(bridge_ip), false, false);
    assert(none is None);
    let joined = port_forward_target_for("container:abc", Some(bridge_ip), false, true);
    assert(joined is None);
    let named_container = port_forward_target_for("container", Some(bridge_ip), false, true);
    assert(named_container == Some(bridge_ip));
}

}
