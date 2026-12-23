use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The Linux number of each CRI signal from 0 (RuntimeDefault) to 34 (SIGXFSZ):
// ABRT 6, ALRM 14, BUS 7, CHLD 17, CLD 17, CONT 18, FPE 8, HUP 1, ILL 4, INT 2,
// IO 29, IOT 6, KILL 9, PIPE 13, POLL 29, PROF 27, PWR 30, QUIT 3, SEGV 11,
// STKFLT 16, STOP 19, SYS 31, TERM 15, TRAP 5, TSTP 20, TTIN 21, TTOU 22,
// URG 23, USR1 10, USR2 12, VTALRM 26, WINCH 28, XCPU 24, XFSZ 25.
spec fn named(s: int) -> u32 {
    seq![0u32, 6, 14, 7, 17, 17, 18, 8, 1, 4, 2, 29, 6, 9, 13, 29, 27, 30, 3, 11, 16, 19, 31, 15, 5, 20, 21, 22, 23, 10, 12, 26, 28, 24, 25][s]
}

fn signal_number(s: i32) -> (result: Option<u32>)
    ensures
        0 <= s <= 34 ==> result == Some(named(s as int)),
        35 <= s <= 65 ==> result == Some((s - 1) as u32),
        (s < 0 || s > 65) ==> result == None::<u32>,
        match result { Some(n) => n <= 64, None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert(named(0) == 0u32);
    let default = signal_number(0);
    assert(default == Some(0u32));
    let abrt = signal_number(1);
    assert(abrt == Some(6u32));
    let kill = signal_number(13);
    assert(kill == Some(9u32));
    let term = signal_number(23);
    assert(term == Some(15u32));
    let usr1 = signal_number(29);
    assert(usr1 == Some(10u32));
    let winch = signal_number(32);
    assert(winch == Some(28u32));
    let xfsz = signal_number(34);
    assert(xfsz == Some(25u32));
    let rtmin = signal_number(35);
    assert(rtmin == Some(34u32));
    let rtmin15 = signal_number(50);
    assert(rtmin15 == Some(49u32));
    let rtmax14 = signal_number(51);
    assert(rtmax14 == Some(50u32));
    let rtmax = signal_number(65);
    assert(rtmax == Some(64u32));
    let above = signal_number(66);
    assert(above == None::<u32>);
    let far = signal_number(99);
    assert(far == None::<u32>);
    let negative = signal_number(-1);
    assert(negative == None::<u32>);
    let lowest = signal_number(i32::MIN);
    assert(lowest == None::<u32>);
    let highest = signal_number(i32::MAX);
    assert(highest == None::<u32>);
}

}
