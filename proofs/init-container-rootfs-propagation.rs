use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// A shared bind: `rshared` or `shared`.
spec fn shared_bind(p: Option<Propagation>) -> bool {
    p == Some(Propagation::RShared) || p == Some(Propagation::Shared)
}

// A slave bind: `rslave` or `slave`.
spec fn slave_bind(p: Option<Propagation>) -> bool {
    p == Some(Propagation::RSlave) || p == Some(Propagation::Slave)
}

fn rootfs_propagation_of(props: &[Option<Propagation>]) -> (result: Option<Propagation>)
    ensures
        (exists|i: int| 0 <= i < props@.len() && shared_bind(#[trigger] props@[i])) ==> result == Some(Propagation::RShared),
        (forall|i: int| 0 <= i < props@.len() ==> !shared_bind(#[trigger] props@[i]))
            && (exists|i: int| 0 <= i < props@.len() && slave_bind(#[trigger] props@[i])) ==> result == Some(Propagation::RSlave),
        (forall|i: int| 0 <= i < props@.len() ==> !shared_bind(#[trigger] props@[i]) && !slave_bind(props@[i])) ==> result == None::<Propagation>,
        result == None::<Propagation> || result == Some(Propagation::RShared) || result == Some(Propagation::RSlave),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none: [Option<Propagation>; 0] = [];
    let r = rootfs_propagation_of(&none);
    assert(r == None::<Propagation>);
    let private: [Option<Propagation>; 3] = [None, Some(Propagation::RPrivate), Some(Propagation::Private)];
    let r = rootfs_propagation_of(&private);
    assert(r == None::<Propagation>);
    let one_slave: [Option<Propagation>; 2] = [Some(Propagation::Private), Some(Propagation::Slave)];
    let r = rootfs_propagation_of(&one_slave);
    assert(r == Some(Propagation::RSlave)) by {
        assert(slave_bind(one_slave@[1]));
    }
    let slave_then_shared: [Option<Propagation>; 3] = [Some(Propagation::RSlave), None, Some(Propagation::Shared)];
    let r = rootfs_propagation_of(&slave_then_shared);
    assert(r == Some(Propagation::RShared)) by {
        assert(shared_bind(slave_then_shared@[2]));
    }
    let shared_then_slave: [Option<Propagation>; 2] = [Some(Propagation::RShared), Some(Propagation::RSlave)];
    let r = rootfs_propagation_of(&shared_then_slave);
    assert(r == Some(Propagation::RShared)) by {
        assert(shared_bind(shared_then_slave@[0]));
    }
}

}
