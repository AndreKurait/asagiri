use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn copy_op_flags(op: u8, flags: u32, readonly_rootfs: bool) -> (result: Option<u32>)
    ensures
        (op != 1 && op != 2 && op != 3) ==> result == None::<u32>,
        (op == 1 && readonly_rootfs) ==> result == Some(flags | 16u32),
        (op == 1 && !readonly_rootfs) ==> result == Some(flags),
        (op == 2 || op == 3) ==> result == Some(flags),
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert(COPY_IN == 1 && COPY_OUT == 2 && COPY_STAT == 3 && COPY_READONLY_ROOTFS == 16);
    let into = copy_op_flags(1, 0, true);
    assert(0u32 | 16u32 == 16u32) by (bit_vector);
    assert(into == Some(16u32));
    let chunked = copy_op_flags(1, 1, true);
    assert(1u32 | 16u32 == 17u32) by (bit_vector);
    assert(chunked == Some(17u32));
    let writable = copy_op_flags(1, 1, false);
    assert(writable == Some(1u32));
    let out = copy_op_flags(2, 0, true);
    assert(out == Some(0u32));
    let stat = copy_op_flags(3, 0, true);
    assert(stat == Some(0u32));
    let export = copy_op_flags(4, 0, true);
    assert(export == None::<u32>);
    let zero = copy_op_flags(0, 0, true);
    assert(zero == None::<u32>);
    let top = copy_op_flags(255, u32::MAX, true);
    assert(top == None::<u32>);
}

}
