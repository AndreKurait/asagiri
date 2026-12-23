use vstd::prelude::*;

verus! {

fn port_of(data: &[u8], at: usize) -> (result: Option<u16>)
    ensures
        at as int + 2 <= data@.len() ==> result == Some((data@[at as int] as int * 256 + data@[at as int + 1] as int) as u16),
        at as int + 2 > data@.len() ==> result == None::<u16>,
        match result {
            Some(port) => port as int / 256 == data@[at as int] as int && port as int % 256 == data@[at as int + 1] as int,
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let http: [u8; 2] = [0x1f, 0x90];
    let r = port_of(&http, 0);
    assert(r == Some(8080u16));
    let pair: [u8; 4] = [0x00, 0x35, 0xff, 0xff];
    let r = port_of(&pair, 0);
    assert(r == Some(53u16));
    let r = port_of(&pair, 2);
    assert(r == Some(65535u16));
    let r = port_of(&pair, 3);
    assert(r == None::<u16>);
    let r = port_of(&pair, 4);
    assert(r == None::<u16>);
    let r = port_of(&pair, 5);
    assert(r == None::<u16>);
    let r = port_of(&pair, usize::MAX);
    assert(r == None::<u16>);
    let r = port_of(&pair, usize::MAX - 1);
    assert(r == None::<u16>);
    let one: [u8; 1] = [7];
    let r = port_of(&one, 0);
    assert(r == None::<u16>);
    let empty: [u8; 0] = [];
    let r = port_of(&empty, 0);
    assert(r == None::<u16>);
}

}
