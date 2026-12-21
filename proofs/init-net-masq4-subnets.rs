use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The masqueraded subnets of the first `n` records, in record order.
spec fn masq(records: Seq<BridgeRecord>, n: int) -> Seq<([u8; 4], u8)>
    decreases n,
{
    if n <= 0 {
        Seq::<([u8; 4], u8)>::empty()
    } else {
        let rest = masq(records, n - 1);
        let r = records[n - 1];
        if !r.internal && r.subnet4 is Some {
            rest.push(r.subnet4->0)
        } else {
            rest
        }
    }
}

/// `subnet` is the subnet of one of the first `n` records, which is not internal.
spec fn from_external(records: Seq<BridgeRecord>, n: int, subnet: ([u8; 4], u8)) -> bool {
    exists|i: int| 0 <= i < n && !(#[trigger] records[i]).internal && records[i].subnet4 == Some(subnet)
}

/// Every masqueraded subnet is the subnet of a record that is not internal,
/// and there are never more of them than records.
proof fn lemma_masq_from_external(records: Seq<BridgeRecord>, n: int)
    requires
        0 <= n <= records.len(),
    ensures
        masq(records, n).len() <= n,
        forall|k: int| 0 <= k < masq(records, n).len() ==> from_external(records, n, #[trigger] masq(records, n)[k]),
    decreases n,
{
    if n > 0 {
        lemma_masq_from_external(records, n - 1);
        let rest = masq(records, n - 1);
        let r = records[n - 1];
        if !r.internal && r.subnet4 is Some {
            assert forall|k: int| 0 <= k < masq(records, n).len() implies from_external(records, n, #[trigger] masq(records, n)[k]) by {
                if k < rest.len() {
                    assert(from_external(records, n - 1, rest[k]));
                    let i = choose|i: int| 0 <= i < n - 1 && !(#[trigger] records[i]).internal && records[i].subnet4 == Some(rest[k]);
                    assert(masq(records, n)[k] == rest[k]);
                    assert(0 <= i < n && !records[i].internal && records[i].subnet4 == Some(masq(records, n)[k]));
                } else {
                    assert(masq(records, n)[k] == r.subnet4->0);
                    assert(0 <= n - 1 < n && !records[n - 1].internal && records[n - 1].subnet4 == Some(masq(records, n)[k]));
                }
            }
        } else {
            assert forall|k: int| 0 <= k < masq(records, n).len() implies from_external(records, n, #[trigger] masq(records, n)[k]) by {
                assert(from_external(records, n - 1, rest[k]));
                let i = choose|i: int| 0 <= i < n - 1 && !(#[trigger] records[i]).internal && records[i].subnet4 == Some(rest[k]);
                assert(0 <= i < n && !records[i].internal && records[i].subnet4 == Some(masq(records, n)[k]));
            }
        }
    }
}

fn masq4_subnets(records: &[BridgeRecord]) -> (result: Vec<([u8; 4], u8)>)
    ensures
        // Exactly the subnets of the records that are not internal, in record order.
        result@ == masq(records@, records@.len() as int),
        // An internal bridge's subnet is never masqueraded: each one comes from an external record.
        forall|k: int| 0 <= k < result@.len() ==> from_external(records@, records@.len() as int, #[trigger] result@[k]),
        result@.len() <= records@.len(),
{
/* EXECUTABLE_BODY */
}

fn record(subnet4: Option<([u8; 4], u8)>, internal: bool) -> (r: BridgeRecord)
    ensures
        r.subnet4 == subnet4,
        r.internal == internal,
{
    BridgeRecord { name: String::new(), subnet4, gw4: None, gw6: None, internal }
}

fn main() {
    let mut records: Vec<BridgeRecord> = Vec::new();
    records.push(record(Some(([172, 17, 0, 0], 16)), false));
    records.push(record(Some(([172, 18, 0, 0], 16)), true));
    records.push(record(None, true));
    records.push(record(None, false));
    records.push(record(Some(([10, 5, 0, 0], 24)), false));
    let out = masq4_subnets(records.as_slice());
    reveal_with_fuel(masq, 6);
    assert(out@.len() == 2);
    assert(out@[0].0[0] == 172 && out@[0].0[1] == 17 && out@[0].0[2] == 0 && out@[0].0[3] == 0 && out@[0].1 == 16);
    assert(out@[1].0[0] == 10 && out@[1].0[1] == 5 && out@[1].1 == 24);

    let none: Vec<BridgeRecord> = Vec::new();
    let out = masq4_subnets(none.as_slice());
    assert(out@.len() == 0);
}

}
