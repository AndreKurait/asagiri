use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn handle_slot(generation: u64, len: usize, decoded: Option<(u64, u64)>) -> (result: Slot)
    ensures
        // Not 16 bytes: not a handle.
        decoded is None ==> result == Slot::Bad,
        // Index 0 of generation u64::MAX is the root, whatever the table.
        decoded == Some((u64::MAX, 0u64)) ==> result == Slot::Root,
        // Another generation's handle is stale.
        forall|g: u64, i: u64| decoded == Some((g, i)) && !(g == u64::MAX && i == 0) && g != generation ==> result == Slot::Stale,
        // This generation: index 0 and indexes past the table are stale.
        forall|i: u64| decoded == Some((generation, i)) && generation != u64::MAX && (i == 0 || i > len) ==> result == Slot::Stale,
        forall|i: u64| decoded == Some((generation, i)) && generation == u64::MAX && i > len ==> result == Slot::Stale,
        // Index i of this generation, 1 to len, is nodes[i - 1].
        forall|i: u64| decoded == Some((generation, i)) && 1 <= i <= len ==> result == Slot::Node((i - 1) as usize),
        // A named node is always inside the table.
        result matches Slot::Node(index) ==> index < len,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let bad = handle_slot(0, 3, None);
    assert(bad == Slot::Bad);
    let root = handle_slot(7, 0, Some((u64::MAX, 0)));
    assert(root == Slot::Root);
    let old = handle_slot(1, 3, Some((0, 1)));
    assert(old == Slot::Stale);
    let zero = handle_slot(1, 3, Some((1, 0)));
    assert(zero == Slot::Stale);
    let first = handle_slot(1, 3, Some((1, 1)));
    assert(first == Slot::Node(0));
    let last = handle_slot(1, 3, Some((1, 3)));
    assert(last == Slot::Node(2));
    let past = handle_slot(1, 3, Some((1, 4)));
    assert(past == Slot::Stale);
    let far = handle_slot(1, 3, Some((1, u64::MAX)));
    assert(far == Slot::Stale);
    let empty = handle_slot(0, 0, Some((0, 1)));
    assert(empty == Slot::Stale);
    let top = handle_slot(u64::MAX, 2, Some((u64::MAX, 2)));
    assert(top == Slot::Node(1));
}

}
