use vstd::prelude::*;

verus! {

fn resize_dims(height: u64, width: u64) -> (result: Option<(u16, u16)>)
    ensures
        (height <= u16::MAX && width <= u16::MAX) ==> result == Some((height as u16, width as u16)),
        height > u16::MAX ==> result == None::<(u16, u16)>,
        width > u16::MAX ==> result == None::<(u16, u16)>,
        match result { Some(dims) => dims.0 as u64 == height && dims.1 as u64 == width, None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let usual = resize_dims(24, 80);
    assert(usual == Some((24u16, 80u16)));
    let zero = resize_dims(0, 0);
    assert(zero == Some((0u16, 0u16)));
    let largest = resize_dims(65535, 65535);
    assert(largest == Some((65535u16, 65535u16)));
    let tall = resize_dims(65536, 80);
    assert(tall == None::<(u16, u16)>);
    let wraps_to_24 = resize_dims(65560, 80);
    assert(wraps_to_24 == None::<(u16, u16)>);
    let wide = resize_dims(24, 65536);
    assert(wide == None::<(u16, u16)>);
    let far = resize_dims(u64::MAX, u64::MAX);
    assert(far == None::<(u16, u16)>);
}

}
