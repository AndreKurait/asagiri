use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn userns_mode(ask: UsernsAsk, uids_empty: bool, gids_empty: bool, host_pid: bool, host_ipc: bool) -> (result: UsernsMode)
    ensures
        // The host's users exactly for NODE without mappings.
        (result == UsernsMode::Host) == (ask == UsernsAsk::Node && uids_empty && gids_empty),
        // An own namespace exactly for POD without hostPID and hostIPC
        // (whatever the mappings: they are validated next).
        (result == UsernsMode::OwnNamespace) == (ask == UsernsAsk::Pod && !host_pid && !host_ipc),
        ask == UsernsAsk::Node && !(uids_empty && gids_empty) ==> result == UsernsMode::NodeWithMappings,
        ask == UsernsAsk::Pod && (host_pid || host_ipc) ==> result == UsernsMode::PodWithHostNamespace,
        ask == UsernsAsk::Other <==> result == UsernsMode::BadMode,
        // NODE does not depend on hostPID or hostIPC.
        ask == UsernsAsk::Node ==> result == UsernsMode::Host || result == UsernsMode::NodeWithMappings,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = userns_mode(UsernsAsk::Node, true, true, true, true);
    assert(r == UsernsMode::Host);
    let r = userns_mode(UsernsAsk::Node, false, true, false, false);
    assert(r == UsernsMode::NodeWithMappings);
    let r = userns_mode(UsernsAsk::Node, true, false, false, false);
    assert(r == UsernsMode::NodeWithMappings);
    let r = userns_mode(UsernsAsk::Pod, false, false, false, false);
    assert(r == UsernsMode::OwnNamespace);
    let r = userns_mode(UsernsAsk::Pod, true, true, false, false);
    assert(r == UsernsMode::OwnNamespace);
    let r = userns_mode(UsernsAsk::Pod, false, false, true, false);
    assert(r == UsernsMode::PodWithHostNamespace);
    let r = userns_mode(UsernsAsk::Pod, false, false, false, true);
    assert(r == UsernsMode::PodWithHostNamespace);
    let r = userns_mode(UsernsAsk::Other, true, true, false, false);
    assert(r == UsernsMode::BadMode);
}

}
