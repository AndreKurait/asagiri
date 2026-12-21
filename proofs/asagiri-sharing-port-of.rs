use vstd::prelude::*;

verus! {

fn port_of(port: Option<u64>) -> (result: Option<u16>)
    ensures
        port.is_none() ==> result == None::<u16>,
        match port { Some(p) => 1 <= p <= 65535 ==> result == Some(p as u16), None => true },
        match port { Some(p) => (p == 0 || p > 65535) ==> result == None::<u16>, None => true },
        result != Some(0u16),
        match result { Some(chosen) => port == Some(chosen as u64), None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none = port_of(None);
    assert(none == None::<u16>);
    let zero = port_of(Some(0));
    assert(zero == None::<u16>);
    let first = port_of(Some(1));
    assert(first == Some(1u16));
    let web = port_of(Some(8080));
    assert(web == Some(8080u16));
    let last = port_of(Some(65535));
    assert(last == Some(65535u16));
    let above = port_of(Some(65536));
    assert(above == None::<u16>);
    let large = port_of(Some(70000));
    assert(large == None::<u16>);
    let largest = port_of(Some(u64::MAX));
    assert(largest == None::<u16>);
}

}
