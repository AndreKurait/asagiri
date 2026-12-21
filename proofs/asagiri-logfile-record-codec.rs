use vstd::prelude::*;

verus! {

/// The four bytes of `n`, most significant first (`u32::to_be_bytes`).
spec fn be4(n: u32) -> Seq<u8> {
    seq![(n >> 24u32) as u8, (n >> 16u32) as u8, (n >> 8u32) as u8, n as u8]
}

/// The eight bytes of `t`, most significant first (`u64::to_be_bytes`).
spec fn be8(t: u64) -> Seq<u8> {
    seq![(t >> 56u64) as u8, (t >> 48u64) as u8, (t >> 40u64) as u8, (t >> 32u64) as u8,
        (t >> 24u64) as u8, (t >> 16u64) as u8, (t >> 8u64) as u8, t as u8]
}

/// The u32 the four bytes of `s` from `o` spell (`u32::from_be_bytes`).
spec fn be32(s: Seq<u8>, o: int) -> u32 {
    ((s[o] as u32) << 24u32) | ((s[o + 1] as u32) << 16u32) | ((s[o + 2] as u32) << 8u32) | (s[o + 3] as u32)
}

/// The u64 the eight bytes of `s` from `o` spell (`u64::from_be_bytes`).
spec fn be64(s: Seq<u8>, o: int) -> u64 {
    ((s[o] as u64) << 56u64) | ((s[o + 1] as u64) << 48u64) | ((s[o + 2] as u64) << 40u64) | ((s[o + 3] as u64) << 32u64)
        | ((s[o + 4] as u64) << 24u64) | ((s[o + 5] as u64) << 16u64) | ((s[o + 6] as u64) << 8u64) | (s[o + 7] as u64)
}

/// The bytes of one record of `data` written at `time` to `stream`.
spec fn frame(stream: u8, time: u64, data: Seq<u8>) -> Seq<u8> {
    let len = (9 + data.len()) as u32;
    be4(len) + seq![stream] + be8(time) + data + be4(len)
}

/// What a 13-byte record head says: the length when it is 9 to `max`, with
/// the stream byte and the time.
spec fn head_value(h: Seq<u8>, max: u32) -> Option<(u32, u8, u64)> {
    let n = be32(h, 0);
    if n < 9 || n > max { None } else { Some((n, h[4], be64(h, 5))) }
}

proof fn be4_reads_back(n: u32)
    ensures be32(be4(n), 0) == n,
{
    assert(((((n >> 24u32) as u8) as u32) << 24u32) | ((((n >> 16u32) as u8) as u32) << 16u32)
        | ((((n >> 8u32) as u8) as u32) << 8u32) | ((n as u8) as u32) == n) by (bit_vector);
}

proof fn be8_reads_back(t: u64)
    ensures be64(be8(t), 0) == t,
{
    assert(
        ((((t >> 56u64) as u8) as u64) << 56u64) | ((((t >> 48u64) as u8) as u64) << 48u64)
            | ((((t >> 40u64) as u8) as u64) << 40u64) | ((((t >> 32u64) as u8) as u64) << 32u64)
            | ((((t >> 24u64) as u8) as u64) << 24u64) | ((((t >> 16u64) as u8) as u64) << 16u64)
            | ((((t >> 8u64) as u8) as u64) << 8u64) | ((t as u8) as u64) == t
    ) by (bit_vector);
}

/// A record the writer makes is read back whole: its head gives the length,
/// the stream byte and the time it was written with, the data follows for
/// length - 9 bytes, and its tail repeats the length.
proof fn round_trip(stream: u8, time: u64, data: Seq<u8>, max: u32)
    requires
        9 + data.len() <= max,
    ensures
        frame(stream, time, data).len() == 17 + data.len(),
        head_value(frame(stream, time, data).subrange(0, 13), max) == Some(((9 + data.len()) as u32, stream, time)),
        frame(stream, time, data).subrange(13, 13 + data.len() as int) == data,
        be32(frame(stream, time, data), 13 + data.len() as int) == 9 + data.len(),
{
    let len = (9 + data.len()) as u32;
    let f = frame(stream, time, data);
    be4_reads_back(len);
    be8_reads_back(time);
    let h = f.subrange(0, 13);
    assert(h.subrange(0, 4) =~= be4(len));
    assert(be32(h, 0) == be32(be4(len), 0));
    assert(h[4] == stream);
    assert(be64(h, 5) == be64(be8(time), 0));
    assert(f.subrange(13, 13 + data.len() as int) =~= data);
    let o = 13 + data.len() as int;
    assert(be32(f, o) == be32(be4(len), 0));
}


fn record_frame(out: &mut Vec<u8>, stream: u8, time: u64, data: &[u8])
    requires
        9 + data@.len() <= usize::MAX,
    ensures
        final(out)@ == old(out)@ + frame(stream, time, data@),
{
/* EXECUTABLE_BODY:frame */
}


fn record_head(head: [u8; 13], max: u32) -> (result: Option<(u32, u8, u64)>)
    ensures
        result == head_value(head@, max),
        result matches Some(v) ==> 9 <= v.0 <= max,
{
/* EXECUTABLE_BODY:head */
}

fn main() {
    let mut out: Vec<u8> = Vec::new();
    out.push(7);
    record_frame(&mut out, 2, 0x0102030405060708, &[b'h', b'i']);
    assert(be4(11u32) =~= seq![0u8, 0, 0, 11]) by (compute);
    let t: u64 = 0x0102030405060708;
    assert(((t >> 56u64) as u8) == 1u8 && ((t >> 48u64) as u8) == 2u8 && ((t >> 40u64) as u8) == 3u8
        && ((t >> 32u64) as u8) == 4u8 && ((t >> 24u64) as u8) == 5u8 && ((t >> 16u64) as u8) == 6u8
        && ((t >> 8u64) as u8) == 7u8 && (t as u8) == 8u8) by (bit_vector)
        requires t == 0x0102030405060708u64;
    assert(be8(t) =~= seq![1u8, 2, 3, 4, 5, 6, 7, 8]);
    assert(out@ =~= seq![7u8, 0, 0, 0, 11, 2, 1, 2, 3, 4, 5, 6, 7, 8, b'h', b'i', 0, 0, 0, 11]);
    let empty: [u8; 0] = [];
    let mut out: Vec<u8> = Vec::new();
    record_frame(&mut out, 1, 0, &empty);
    assert(be4(9u32) =~= seq![0u8, 0, 0, 9]) by (compute);
    assert(be8(0u64) =~= seq![0u8, 0, 0, 0, 0, 0, 0, 0]) by (compute);
    assert(out@ =~= seq![0u8, 0, 0, 9, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 9]);
    // The shortest and the longest lengths are read; one outside each is not.
    let max: u32 = 16393;
    let a: [u8; 13] = [0, 0, 0, 9, 1, 0, 0, 0, 0, 0, 0, 0, 5];
    let h = record_head(a, max);
    assert(a@ =~= seq![0u8, 0, 0, 9, 1, 0, 0, 0, 0, 0, 0, 0, 5]);
    assert(head_value(seq![0u8, 0, 0, 9, 1, 0, 0, 0, 0, 0, 0, 0, 5], 16393u32) == Some((9u32, 1u8, 5u64))) by (compute);
    assert(h == Some((9u32, 1u8, 5u64)));
    let a: [u8; 13] = [0, 0, 0, 8, 1, 0, 0, 0, 0, 0, 0, 0, 5];
    let h = record_head(a, max);
    assert(a@ =~= seq![0u8, 0, 0, 8, 1, 0, 0, 0, 0, 0, 0, 0, 5]);
    assert(head_value(seq![0u8, 0, 0, 8, 1, 0, 0, 0, 0, 0, 0, 0, 5], 16393u32) == None::<(u32, u8, u64)>) by (compute);
    assert(h == None::<(u32, u8, u64)>);
    let a: [u8; 13] = [0, 0, 0x40, 0x09, 2, 0, 0, 0, 0, 0, 0, 0x01, 0x02];
    let h = record_head(a, max);
    assert(a@ =~= seq![0u8, 0, 0x40, 0x09, 2, 0, 0, 0, 0, 0, 0, 0x01, 0x02]);
    assert(head_value(seq![0u8, 0, 0x40, 0x09, 2, 0, 0, 0, 0, 0, 0, 0x01, 0x02], 16393u32) == Some((16393u32, 2u8, 258u64))) by (compute);
    assert(h == Some((16393u32, 2u8, 258u64)));
    let a: [u8; 13] = [0, 0, 0x40, 0x0a, 2, 0, 0, 0, 0, 0, 0, 0, 0];
    let h = record_head(a, max);
    assert(a@ =~= seq![0u8, 0, 0x40, 0x0a, 2, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert(head_value(seq![0u8, 0, 0x40, 0x0a, 2, 0, 0, 0, 0, 0, 0, 0, 0], 16393u32) == None::<(u32, u8, u64)>) by (compute);
    assert(h == None::<(u32, u8, u64)>);
    // The stream byte is passed on as it is; the caller refuses unknown ones.
    let a: [u8; 13] = [0, 0, 0, 9, 3, 0, 0, 0, 0, 0, 0, 0, 0];
    let h = record_head(a, max);
    assert(a@ =~= seq![0u8, 0, 0, 9, 3, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert(head_value(seq![0u8, 0, 0, 9, 3, 0, 0, 0, 0, 0, 0, 0, 0], 16393u32) == Some((9u32, 3u8, 0u64))) by (compute);
    assert(h == Some((9u32, 3u8, 0u64)));
}

}
