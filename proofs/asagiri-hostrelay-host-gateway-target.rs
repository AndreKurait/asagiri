use vstd::prelude::*;

verus! {

fn host_gateway_target(dst_ip: [u8; 4], dst_port: u16, host_addr: [u8; 4]) -> (result: Option<u16>)
    ensures
        result == (if dst_ip@ =~= host_addr@ && dst_port != 0 && dst_port != 53 { Some(dst_port) } else { None::<u16> }),
        !(dst_ip@ =~= host_addr@) ==> result == None::<u16>,
        dst_port == 0 ==> result == None::<u16>,
        dst_port == 53 ==> result == None::<u16>,
        match result { Some(port) => port == dst_port && dst_ip@ =~= host_addr@, None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let host: [u8; 4] = [192, 168, 65, 254];
    let relayed = host_gateway_target(host, 17433, host);
    assert(relayed == Some(17433u16));
    let web = host_gateway_target(host, 80, host);
    assert(web == Some(80u16));
    let one = host_gateway_target(host, 1, host);
    assert(one == Some(1u16));
    let top = host_gateway_target(host, 65535, host);
    assert(top == Some(65535u16));
    let below_dns = host_gateway_target(host, 52, host);
    assert(below_dns == Some(52u16));
    let above_dns = host_gateway_target(host, 54, host);
    assert(above_dns == Some(54u16));
    let zero = host_gateway_target(host, 0, host);
    assert(zero == None::<u16>);
    let dns = host_gateway_target(host, 53, host);
    assert(dns == None::<u16>);
    let bridge: [u8; 4] = [172, 17, 0, 1];
    assert(!(bridge@ =~= host@)) by { assert(bridge@[0] != host@[0]); }
    let wrong = host_gateway_target(bridge, 17433, host);
    assert(wrong == None::<u16>);
    let loopback: [u8; 4] = [127, 0, 0, 1];
    assert(!(loopback@ =~= host@)) by { assert(loopback@[0] != host@[0]); }
    let lo = host_gateway_target(loopback, 17433, host);
    assert(lo == None::<u16>);
    let last_byte: [u8; 4] = [192, 168, 65, 253];
    assert(!(last_byte@ =~= host@)) by { assert(last_byte@[3] != host@[3]); }
    let near = host_gateway_target(last_byte, 17433, host);
    assert(near == None::<u16>);
}

}
