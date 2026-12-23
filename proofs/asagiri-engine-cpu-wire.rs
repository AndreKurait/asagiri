use vstd::prelude::*;

verus! {

fn cpu_wire(cpu_quota: i64, cpu_period: u32, nano_cpus: i64) -> (result: (u64, u32))
    ensures
        cpu_quota > 0 ==> result.0 == cpu_quota && result.1 == cpu_period,
        cpu_quota <= 0 && nano_cpus > 0 ==> result.0 == nano_cpus / 10_000 && result.1 == 100_000,
        cpu_quota <= 0 && nano_cpus <= 0 ==> result.0 == 0 && result.1 == cpu_period,
        cpu_quota <= 0 && 0 < nano_cpus < 10_000 ==> result.0 == 0,
        result.0 <= i64::MAX,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let quota = cpu_wire(20_000, 100_000, 1_500_000_000);
    assert(quota.0 == 20_000 && quota.1 == 100_000);
    let top = cpu_wire(i64::MAX, 7, 0);
    assert(top.0 == 9_223_372_036_854_775_807u64 && top.1 == 7);
    let cpus = cpu_wire(0, 0, 1_500_000_000);
    assert(cpus.0 == 150_000 && cpus.1 == 100_000);
    let unlimited = cpu_wire(-1, 50_000, 1_500_000_000);
    assert(unlimited.0 == 150_000 && unlimited.1 == 100_000);
    let tiny = cpu_wire(0, 0, 1);
    assert(tiny.0 == 0 && tiny.1 == 100_000);
    let smallest = cpu_wire(0, 0, 10_000);
    assert(smallest.0 == 1 && smallest.1 == 100_000);
    let most = cpu_wire(i64::MIN, 0, i64::MAX);
    assert(most.0 == 922_337_203_685_477u64 && most.1 == 100_000);
    let none = cpu_wire(-1, 50_000, -5);
    assert(none.0 == 0 && none.1 == 50_000);
    let zero = cpu_wire(0, 0, 0);
    assert(zero.0 == 0 && zero.1 == 0);
}

}
