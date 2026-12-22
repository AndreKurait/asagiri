use vstd::prelude::*;

verus! {

/// Every fact the stat header's mode gives the docker CLI, bit by bit, from
/// the four steps of the computation. Go's bits: ModeDir 0x8000_0000,
/// ModeSymlink 0x0800_0000, ModeDevice 0x0400_0000, ModeNamedPipe
/// 0x0200_0000, ModeSocket 0x0100_0000, ModeSetuid 0x0080_0000, ModeSetgid
/// 0x0040_0000, ModeCharDevice 0x0020_0000, ModeSticky 0x0010_0000.
proof fn go_bits(mode: u32, m0: u32, m1: u32, m2: u32, m3: u32, m: u32)
    requires
        m0 == mode & 0o777u32,
        mode & 0o170000u32 == 0o040000u32 ==> m1 == m0 | 0x8000_0000u32,
        mode & 0o170000u32 == 0o120000u32 ==> m1 == m0 | 0x0800_0000u32,
        mode & 0o170000u32 == 0o060000u32 ==> m1 == m0 | 0x0400_0000u32,
        mode & 0o170000u32 == 0o020000u32 ==> m1 == m0 | 0x0420_0000u32,
        mode & 0o170000u32 == 0o010000u32 ==> m1 == m0 | 0x0200_0000u32,
        mode & 0o170000u32 == 0o140000u32 ==> m1 == m0 | 0x0100_0000u32,
        mode & 0o170000u32 != 0o040000u32 && mode & 0o170000u32 != 0o120000u32
            && mode & 0o170000u32 != 0o060000u32 && mode & 0o170000u32 != 0o020000u32
            && mode & 0o170000u32 != 0o010000u32 && mode & 0o170000u32 != 0o140000u32 ==> m1 == m0 | 0u32,
        mode & 0o4000u32 != 0 ==> m2 == m1 | 0x0080_0000u32,
        mode & 0o4000u32 == 0 ==> m2 == m1,
        mode & 0o2000u32 != 0 ==> m3 == m2 | 0x0040_0000u32,
        mode & 0o2000u32 == 0 ==> m3 == m2,
        mode & 0o1000u32 != 0 ==> m == m3 | 0x0010_0000u32,
        mode & 0o1000u32 == 0 ==> m == m3,
    ensures
        m & 0o777u32 == mode & 0o777u32,
        (m & 0x8000_0000u32 != 0) == (mode & 0o170000u32 == 0o040000u32),
        (m & 0x0800_0000u32 != 0) == (mode & 0o170000u32 == 0o120000u32),
        (m & 0x0400_0000u32 != 0) == (mode & 0o170000u32 == 0o060000u32 || mode & 0o170000u32 == 0o020000u32),
        (m & 0x0020_0000u32 != 0) == (mode & 0o170000u32 == 0o020000u32),
        (m & 0x0200_0000u32 != 0) == (mode & 0o170000u32 == 0o010000u32),
        (m & 0x0100_0000u32 != 0) == (mode & 0o170000u32 == 0o140000u32),
        (m & 0x0080_0000u32 != 0) == (mode & 0o4000u32 != 0),
        (m & 0x0040_0000u32 != 0) == (mode & 0o2000u32 != 0),
        (m & 0x0010_0000u32 != 0) == (mode & 0o1000u32 != 0),
        m & 0x700F_FE00u32 == 0,
{
    assert(
        m & 0o777u32 == mode & 0o777u32
        && (m & 0x8000_0000u32 != 0) == (mode & 0o170000u32 == 0o040000u32)
        && (m & 0x0800_0000u32 != 0) == (mode & 0o170000u32 == 0o120000u32)
        && (m & 0x0400_0000u32 != 0) == (mode & 0o170000u32 == 0o060000u32 || mode & 0o170000u32 == 0o020000u32)
        && (m & 0x0020_0000u32 != 0) == (mode & 0o170000u32 == 0o020000u32)
        && (m & 0x0200_0000u32 != 0) == (mode & 0o170000u32 == 0o010000u32)
        && (m & 0x0100_0000u32 != 0) == (mode & 0o170000u32 == 0o140000u32)
        && (m & 0x0080_0000u32 != 0) == (mode & 0o4000u32 != 0)
        && (m & 0x0040_0000u32 != 0) == (mode & 0o2000u32 != 0)
        && (m & 0x0010_0000u32 != 0) == (mode & 0o1000u32 != 0)
        && m & 0x700F_FE00u32 == 0
    ) by (bit_vector)
        requires
            m0 == mode & 0o777u32,
            mode & 0o170000u32 == 0o040000u32 ==> m1 == m0 | 0x8000_0000u32,
            mode & 0o170000u32 == 0o120000u32 ==> m1 == m0 | 0x0800_0000u32,
            mode & 0o170000u32 == 0o060000u32 ==> m1 == m0 | 0x0400_0000u32,
            mode & 0o170000u32 == 0o020000u32 ==> m1 == m0 | 0x0420_0000u32,
            mode & 0o170000u32 == 0o010000u32 ==> m1 == m0 | 0x0200_0000u32,
            mode & 0o170000u32 == 0o140000u32 ==> m1 == m0 | 0x0100_0000u32,
            mode & 0o170000u32 != 0o040000u32 && mode & 0o170000u32 != 0o120000u32
                && mode & 0o170000u32 != 0o060000u32 && mode & 0o170000u32 != 0o020000u32
                && mode & 0o170000u32 != 0o010000u32 && mode & 0o170000u32 != 0o140000u32 ==> m1 == m0 | 0u32,
            mode & 0o4000u32 != 0 ==> m2 == m1 | 0x0080_0000u32,
            mode & 0o4000u32 == 0 ==> m2 == m1,
            mode & 0o2000u32 != 0 ==> m3 == m2 | 0x0040_0000u32,
            mode & 0o2000u32 == 0 ==> m3 == m2,
            mode & 0o1000u32 != 0 ==> m == m3 | 0x0010_0000u32,
            mode & 0o1000u32 == 0 ==> m == m3;
}

fn go_file_mode(mode: u32) -> (result: u32)
    ensures
        // The nine permission bits, unchanged.
        result & 0o777u32 == mode & 0o777u32,
        // ModeDir exactly for a directory.
        (result & 0x8000_0000u32 != 0) == (mode & 0o170000u32 == 0o040000u32),
        // ModeSymlink exactly for a symbolic link.
        (result & 0x0800_0000u32 != 0) == (mode & 0o170000u32 == 0o120000u32),
        // ModeDevice exactly for a block or character device.
        (result & 0x0400_0000u32 != 0) == (mode & 0o170000u32 == 0o060000u32 || mode & 0o170000u32 == 0o020000u32),
        // ModeCharDevice exactly for a character device.
        (result & 0x0020_0000u32 != 0) == (mode & 0o170000u32 == 0o020000u32),
        // ModeNamedPipe exactly for a FIFO.
        (result & 0x0200_0000u32 != 0) == (mode & 0o170000u32 == 0o010000u32),
        // ModeSocket exactly for a socket.
        (result & 0x0100_0000u32 != 0) == (mode & 0o170000u32 == 0o140000u32),
        // ModeSetuid, ModeSetgid and ModeSticky exactly for their Unix bits.
        (result & 0x0080_0000u32 != 0) == (mode & 0o4000u32 != 0),
        (result & 0x0040_0000u32 != 0) == (mode & 0o2000u32 != 0),
        (result & 0x0010_0000u32 != 0) == (mode & 0o1000u32 != 0),
        // No other bit, whatever else the mode carries.
        result & 0x700F_FE00u32 == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // A directory with mode 0755: ModeDir and the permissions.
    let dir = go_file_mode(0o040755u32);
    assert(dir == 0x8000_01EDu32) by (bit_vector)
        requires
            dir & 0o777u32 == 0o040755u32 & 0o777u32,
            (dir & 0x8000_0000u32 != 0) == (0o040755u32 & 0o170000u32 == 0o040000u32),
            (dir & 0x0800_0000u32 != 0) == (0o040755u32 & 0o170000u32 == 0o120000u32),
            (dir & 0x0400_0000u32 != 0) == (0o040755u32 & 0o170000u32 == 0o060000u32 || 0o040755u32 & 0o170000u32 == 0o020000u32),
            (dir & 0x0020_0000u32 != 0) == (0o040755u32 & 0o170000u32 == 0o020000u32),
            (dir & 0x0200_0000u32 != 0) == (0o040755u32 & 0o170000u32 == 0o010000u32),
            (dir & 0x0100_0000u32 != 0) == (0o040755u32 & 0o170000u32 == 0o140000u32),
            (dir & 0x0080_0000u32 != 0) == (0o040755u32 & 0o4000u32 != 0),
            (dir & 0x0040_0000u32 != 0) == (0o040755u32 & 0o2000u32 != 0),
            (dir & 0x0010_0000u32 != 0) == (0o040755u32 & 0o1000u32 != 0),
            dir & 0x700F_FE00u32 == 0;
    // A regular file: the permissions only.
    let file = go_file_mode(0o100644u32);
    assert(file == 0x0000_01A4u32) by (bit_vector)
        requires
            file & 0o777u32 == 0o100644u32 & 0o777u32,
            (file & 0x8000_0000u32 != 0) == (0o100644u32 & 0o170000u32 == 0o040000u32),
            (file & 0x0800_0000u32 != 0) == (0o100644u32 & 0o170000u32 == 0o120000u32),
            (file & 0x0400_0000u32 != 0) == (0o100644u32 & 0o170000u32 == 0o060000u32 || 0o100644u32 & 0o170000u32 == 0o020000u32),
            (file & 0x0020_0000u32 != 0) == (0o100644u32 & 0o170000u32 == 0o020000u32),
            (file & 0x0200_0000u32 != 0) == (0o100644u32 & 0o170000u32 == 0o010000u32),
            (file & 0x0100_0000u32 != 0) == (0o100644u32 & 0o170000u32 == 0o140000u32),
            (file & 0x0080_0000u32 != 0) == (0o100644u32 & 0o4000u32 != 0),
            (file & 0x0040_0000u32 != 0) == (0o100644u32 & 0o2000u32 != 0),
            (file & 0x0010_0000u32 != 0) == (0o100644u32 & 0o1000u32 != 0),
            file & 0x700F_FE00u32 == 0;
    // A setuid, setgid, sticky character device: ModeDevice, ModeCharDevice and the three bits.
    let chr = go_file_mode(0o027666u32);
    assert(chr == 0x04F0_01B6u32) by (bit_vector)
        requires
            chr & 0o777u32 == 0o027666u32 & 0o777u32,
            (chr & 0x8000_0000u32 != 0) == (0o027666u32 & 0o170000u32 == 0o040000u32),
            (chr & 0x0800_0000u32 != 0) == (0o027666u32 & 0o170000u32 == 0o120000u32),
            (chr & 0x0400_0000u32 != 0) == (0o027666u32 & 0o170000u32 == 0o060000u32 || 0o027666u32 & 0o170000u32 == 0o020000u32),
            (chr & 0x0020_0000u32 != 0) == (0o027666u32 & 0o170000u32 == 0o020000u32),
            (chr & 0x0200_0000u32 != 0) == (0o027666u32 & 0o170000u32 == 0o010000u32),
            (chr & 0x0100_0000u32 != 0) == (0o027666u32 & 0o170000u32 == 0o140000u32),
            (chr & 0x0080_0000u32 != 0) == (0o027666u32 & 0o4000u32 != 0),
            (chr & 0x0040_0000u32 != 0) == (0o027666u32 & 0o2000u32 != 0),
            (chr & 0x0010_0000u32 != 0) == (0o027666u32 & 0o1000u32 != 0),
            chr & 0x700F_FE00u32 == 0;
    // A symbolic link.
    let link = go_file_mode(0o120777u32);
    assert(link == 0x0800_01FFu32) by (bit_vector)
        requires
            link & 0o777u32 == 0o120777u32 & 0o777u32,
            (link & 0x8000_0000u32 != 0) == (0o120777u32 & 0o170000u32 == 0o040000u32),
            (link & 0x0800_0000u32 != 0) == (0o120777u32 & 0o170000u32 == 0o120000u32),
            (link & 0x0400_0000u32 != 0) == (0o120777u32 & 0o170000u32 == 0o060000u32 || 0o120777u32 & 0o170000u32 == 0o020000u32),
            (link & 0x0020_0000u32 != 0) == (0o120777u32 & 0o170000u32 == 0o020000u32),
            (link & 0x0200_0000u32 != 0) == (0o120777u32 & 0o170000u32 == 0o010000u32),
            (link & 0x0100_0000u32 != 0) == (0o120777u32 & 0o170000u32 == 0o140000u32),
            (link & 0x0080_0000u32 != 0) == (0o120777u32 & 0o4000u32 != 0),
            (link & 0x0040_0000u32 != 0) == (0o120777u32 & 0o2000u32 != 0),
            (link & 0x0010_0000u32 != 0) == (0o120777u32 & 0o1000u32 != 0),
            link & 0x700F_FE00u32 == 0;
    // A FIFO.
    let fifo = go_file_mode(0o010600u32);
    assert(fifo == 0x0200_0180u32) by (bit_vector)
        requires
            fifo & 0o777u32 == 0o010600u32 & 0o777u32,
            (fifo & 0x8000_0000u32 != 0) == (0o010600u32 & 0o170000u32 == 0o040000u32),
            (fifo & 0x0800_0000u32 != 0) == (0o010600u32 & 0o170000u32 == 0o120000u32),
            (fifo & 0x0400_0000u32 != 0) == (0o010600u32 & 0o170000u32 == 0o060000u32 || 0o010600u32 & 0o170000u32 == 0o020000u32),
            (fifo & 0x0020_0000u32 != 0) == (0o010600u32 & 0o170000u32 == 0o020000u32),
            (fifo & 0x0200_0000u32 != 0) == (0o010600u32 & 0o170000u32 == 0o010000u32),
            (fifo & 0x0100_0000u32 != 0) == (0o010600u32 & 0o170000u32 == 0o140000u32),
            (fifo & 0x0080_0000u32 != 0) == (0o010600u32 & 0o4000u32 != 0),
            (fifo & 0x0040_0000u32 != 0) == (0o010600u32 & 0o2000u32 != 0),
            (fifo & 0x0010_0000u32 != 0) == (0o010600u32 & 0o1000u32 != 0),
            fifo & 0x700F_FE00u32 == 0;
    // A socket.
    let sock = go_file_mode(0o140755u32);
    assert(sock == 0x0100_01EDu32) by (bit_vector)
        requires
            sock & 0o777u32 == 0o140755u32 & 0o777u32,
            (sock & 0x8000_0000u32 != 0) == (0o140755u32 & 0o170000u32 == 0o040000u32),
            (sock & 0x0800_0000u32 != 0) == (0o140755u32 & 0o170000u32 == 0o120000u32),
            (sock & 0x0400_0000u32 != 0) == (0o140755u32 & 0o170000u32 == 0o060000u32 || 0o140755u32 & 0o170000u32 == 0o020000u32),
            (sock & 0x0020_0000u32 != 0) == (0o140755u32 & 0o170000u32 == 0o020000u32),
            (sock & 0x0200_0000u32 != 0) == (0o140755u32 & 0o170000u32 == 0o010000u32),
            (sock & 0x0100_0000u32 != 0) == (0o140755u32 & 0o170000u32 == 0o140000u32),
            (sock & 0x0080_0000u32 != 0) == (0o140755u32 & 0o4000u32 != 0),
            (sock & 0x0040_0000u32 != 0) == (0o140755u32 & 0o2000u32 != 0),
            (sock & 0x0010_0000u32 != 0) == (0o140755u32 & 0o1000u32 != 0),
            sock & 0x700F_FE00u32 == 0;
    // A block device.
    let blk = go_file_mode(0o060660u32);
    assert(blk == 0x0400_01B0u32) by (bit_vector)
        requires
            blk & 0o777u32 == 0o060660u32 & 0o777u32,
            (blk & 0x8000_0000u32 != 0) == (0o060660u32 & 0o170000u32 == 0o040000u32),
            (blk & 0x0800_0000u32 != 0) == (0o060660u32 & 0o170000u32 == 0o120000u32),
            (blk & 0x0400_0000u32 != 0) == (0o060660u32 & 0o170000u32 == 0o060000u32 || 0o060660u32 & 0o170000u32 == 0o020000u32),
            (blk & 0x0020_0000u32 != 0) == (0o060660u32 & 0o170000u32 == 0o020000u32),
            (blk & 0x0200_0000u32 != 0) == (0o060660u32 & 0o170000u32 == 0o010000u32),
            (blk & 0x0100_0000u32 != 0) == (0o060660u32 & 0o170000u32 == 0o140000u32),
            (blk & 0x0080_0000u32 != 0) == (0o060660u32 & 0o4000u32 != 0),
            (blk & 0x0040_0000u32 != 0) == (0o060660u32 & 0o2000u32 != 0),
            (blk & 0x0010_0000u32 != 0) == (0o060660u32 & 0o1000u32 != 0),
            blk & 0x700F_FE00u32 == 0;
    // A sticky directory (/tmp).
    let tmp = go_file_mode(0o041777u32);
    assert(tmp == 0x8010_01FFu32) by (bit_vector)
        requires
            tmp & 0o777u32 == 0o041777u32 & 0o777u32,
            (tmp & 0x8000_0000u32 != 0) == (0o041777u32 & 0o170000u32 == 0o040000u32),
            (tmp & 0x0800_0000u32 != 0) == (0o041777u32 & 0o170000u32 == 0o120000u32),
            (tmp & 0x0400_0000u32 != 0) == (0o041777u32 & 0o170000u32 == 0o060000u32 || 0o041777u32 & 0o170000u32 == 0o020000u32),
            (tmp & 0x0020_0000u32 != 0) == (0o041777u32 & 0o170000u32 == 0o020000u32),
            (tmp & 0x0200_0000u32 != 0) == (0o041777u32 & 0o170000u32 == 0o010000u32),
            (tmp & 0x0100_0000u32 != 0) == (0o041777u32 & 0o170000u32 == 0o140000u32),
            (tmp & 0x0080_0000u32 != 0) == (0o041777u32 & 0o4000u32 != 0),
            (tmp & 0x0040_0000u32 != 0) == (0o041777u32 & 0o2000u32 != 0),
            (tmp & 0x0010_0000u32 != 0) == (0o041777u32 & 0o1000u32 != 0),
            tmp & 0x700F_FE00u32 == 0;
    // Type 0o170000, which Unix does not use, and every high bit: no type bit, nothing above.
    let all = go_file_mode(0xFFFF_FFFFu32);
    assert(all == 0x00D0_01FFu32) by (bit_vector)
        requires
            all & 0o777u32 == 0xFFFF_FFFFu32 & 0o777u32,
            (all & 0x8000_0000u32 != 0) == (0xFFFF_FFFFu32 & 0o170000u32 == 0o040000u32),
            (all & 0x0800_0000u32 != 0) == (0xFFFF_FFFFu32 & 0o170000u32 == 0o120000u32),
            (all & 0x0400_0000u32 != 0) == (0xFFFF_FFFFu32 & 0o170000u32 == 0o060000u32 || 0xFFFF_FFFFu32 & 0o170000u32 == 0o020000u32),
            (all & 0x0020_0000u32 != 0) == (0xFFFF_FFFFu32 & 0o170000u32 == 0o020000u32),
            (all & 0x0200_0000u32 != 0) == (0xFFFF_FFFFu32 & 0o170000u32 == 0o010000u32),
            (all & 0x0100_0000u32 != 0) == (0xFFFF_FFFFu32 & 0o170000u32 == 0o140000u32),
            (all & 0x0080_0000u32 != 0) == (0xFFFF_FFFFu32 & 0o4000u32 != 0),
            (all & 0x0040_0000u32 != 0) == (0xFFFF_FFFFu32 & 0o2000u32 != 0),
            (all & 0x0010_0000u32 != 0) == (0xFFFF_FFFFu32 & 0o1000u32 != 0),
            all & 0x700F_FE00u32 == 0;
    // No bits at all.
    let zero = go_file_mode(0u32);
    assert(zero == 0u32) by (bit_vector)
        requires
            zero & 0o777u32 == 0u32 & 0o777u32,
            (zero & 0x8000_0000u32 != 0) == (0u32 & 0o170000u32 == 0o040000u32),
            (zero & 0x0800_0000u32 != 0) == (0u32 & 0o170000u32 == 0o120000u32),
            (zero & 0x0400_0000u32 != 0) == (0u32 & 0o170000u32 == 0o060000u32 || 0u32 & 0o170000u32 == 0o020000u32),
            (zero & 0x0020_0000u32 != 0) == (0u32 & 0o170000u32 == 0o020000u32),
            (zero & 0x0200_0000u32 != 0) == (0u32 & 0o170000u32 == 0o010000u32),
            (zero & 0x0100_0000u32 != 0) == (0u32 & 0o170000u32 == 0o140000u32),
            (zero & 0x0080_0000u32 != 0) == (0u32 & 0o4000u32 != 0),
            (zero & 0x0040_0000u32 != 0) == (0u32 & 0o2000u32 != 0),
            (zero & 0x0010_0000u32 != 0) == (0u32 & 0o1000u32 != 0),
            zero & 0x700F_FE00u32 == 0;
}

}
