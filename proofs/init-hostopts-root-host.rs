use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The line maps container id 0 to at least one host id.
spec fn maps_root(map: IdMap) -> bool {
    map.container_id == 0 && map.length > 0
}

fn root_host(maps: &[IdMap]) -> (result: Option<u32>)
    ensures
        // Some: the host id of the first line that maps container id 0.
        match result {
            Some(host) => exists|k: int| 0 <= k < maps@.len() && maps_root(#[trigger] maps@[k]) && maps@[k].host_id == host
                && forall|j: int| 0 <= j < k ==> !maps_root(#[trigger] maps@[j]),
            None => true,
        },
        // None: no line maps container id 0.
        result is None <==> forall|k: int| 0 <= k < maps@.len() ==> !maps_root(#[trigger] maps@[k]),
        maps@.len() == 0 ==> result == None::<u32>,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [IdMap; 0] = [];
    let none = root_host(&empty);
    assert(none == None::<u32>);
    let one = [IdMap { container_id: 0, host_id: 65536, length: 65536 }];
    let host = root_host(&one);
    assert(maps_root(one@[0]));
    assert(host == Some(65536u32));
    // A zero-length line and a line for another container id are passed over;
    // of two lines for id 0 the first wins.
    let mixed = [
        IdMap { container_id: 0, host_id: 1, length: 0 },
        IdMap { container_id: 1, host_id: 2, length: 10 },
        IdMap { container_id: 0, host_id: 100000, length: 1 },
        IdMap { container_id: 0, host_id: 200000, length: 5 },
    ];
    let host = root_host(&mixed);
    assert(!maps_root(mixed@[0]));
    assert(!maps_root(mixed@[1]));
    assert(maps_root(mixed@[2]));
    assert(host == Some(100000u32));
    let empty_line = [IdMap { container_id: 0, host_id: 65536, length: 0 }];
    let none = root_host(&empty_line);
    assert(!maps_root(empty_line@[0]));
    assert(none == None::<u32>);
}

}
