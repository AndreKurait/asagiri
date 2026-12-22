use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The value `u16::from_le_bytes` reads from two bytes.
spec fn le16(b0: u8, b1: u8) -> u16 {
    (b0 as u16) | ((b1 as u16) << 8u16)
}

// The value `u32::from_le_bytes` reads from four bytes.
spec fn le32(b0: u8, b1: u8, b2: u8, b3: u8) -> u32 {
    (b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32)
}

// The value `u64::from_le_bytes` reads from eight bytes.
spec fn le64(b0: u8, b1: u8, b2: u8, b3: u8, b4: u8, b5: u8, b6: u8, b7: u8) -> u64 {
    (b0 as u64) | ((b1 as u64) << 8u64) | ((b2 as u64) << 16u64) | ((b3 as u64) << 24u64)
        | ((b4 as u64) << 32u64) | ((b5 as u64) << 40u64) | ((b6 as u64) << 48u64) | ((b7 as u64) << 56u64)
}

spec fn u32_at(s: Seq<u8>, i: int) -> u32 {
    le32(s[i], s[i + 1], s[i + 2], s[i + 3])
}

spec fn u64_at(s: Seq<u8>, i: int) -> u64 {
    le64(s[i], s[i + 1], s[i + 2], s[i + 3], s[i + 4], s[i + 5], s[i + 6], s[i + 7])
}

// The kind field of a frame of at least six bytes.
spec fn kind_of(f: Seq<u8>) -> u16 {
    le16(f[4], f[5])
}

// Everything after the length and the kind.
spec fn payload(f: Seq<u8>) -> Seq<u8> {
    f.subrange(6, f.len() as int)
}

// Hello, Welcome, Refused, Open, Notice, Goodbye, Attest and Join carry strings.
spec fn string_kind(k: u16) -> bool {
    k == 1 || k == 2 || k == 3 || k == 4 || k == 11 || k == 12 || k == 14 || k == 15
}

proof fn le64_halves(b0: u8, b1: u8, b2: u8, b3: u8, b4: u8, b5: u8, b6: u8, b7: u8)
    ensures
        ((b0 as u64) | ((b1 as u64) << 8u64) | ((b2 as u64) << 16u64) | ((b3 as u64) << 24u64))
            | (((b4 as u64) | ((b5 as u64) << 8u64) | ((b6 as u64) << 16u64) | ((b7 as u64) << 24u64)) << 32u64)
            == le64(b0, b1, b2, b3, b4, b5, b6, b7),
{
    assert(((b0 as u64) | ((b1 as u64) << 8u64) | ((b2 as u64) << 16u64) | ((b3 as u64) << 24u64))
        | (((b4 as u64) | ((b5 as u64) << 8u64) | ((b6 as u64) << 16u64) | ((b7 as u64) << 24u64)) << 32u64)
        == (b0 as u64) | ((b1 as u64) << 8u64) | ((b2 as u64) << 16u64) | ((b3 as u64) << 24u64)
        | ((b4 as u64) << 32u64) | ((b5 as u64) << 40u64) | ((b6 as u64) << 48u64) | ((b7 as u64) << 56u64))
        by (bit_vector);
}

fn decode_fixed(frame: &[u8]) -> (result: Fixed<'_>)
    ensures
        frame@.len() < 6 ==> result is Truncated,
        frame@.len() >= 6 && string_kind(kind_of(frame@)) ==> match result {
            Fixed::Strings(k) => k == kind_of(frame@),
            _ => false,
        },
        frame@.len() >= 6 && (kind_of(frame@) == 0 || kind_of(frame@) > 17) ==> match result {
            Fixed::UnknownKind(k) => k == kind_of(frame@),
            _ => false,
        },
        frame@.len() >= 6 && kind_of(frame@) == 16 ==> result is Joined,
        frame@.len() >= 6 && kind_of(frame@) == 5 ==> if payload(frame@).len() < 4 {
            result is Truncated
        } else {
            match result {
                Fixed::Data { stream, data } => stream == u32_at(payload(frame@), 0)
                    && data@ == payload(frame@).subrange(4, payload(frame@).len() as int),
                _ => false,
            }
        },
        frame@.len() >= 6 && kind_of(frame@) == 6 ==> if payload(frame@).len() < 8 {
            result is Truncated
        } else {
            match result {
                Fixed::Window { stream, credit } => stream == u32_at(payload(frame@), 0)
                    && credit == u32_at(payload(frame@), 4),
                _ => false,
            }
        },
        frame@.len() >= 6 && kind_of(frame@) == 7 ==> if payload(frame@).len() < 4 {
            result is Truncated
        } else {
            match result {
                Fixed::Close { stream } => stream == u32_at(payload(frame@), 0),
                _ => false,
            }
        },
        frame@.len() >= 6 && kind_of(frame@) == 8 ==> if payload(frame@).len() < 4 {
            result is Truncated
        } else {
            match result {
                Fixed::Reset { stream } => stream == u32_at(payload(frame@), 0),
                _ => false,
            }
        },
        frame@.len() >= 6 && kind_of(frame@) == 9 ==> if payload(frame@).len() < 8 {
            result is Truncated
        } else {
            match result {
                Fixed::Ping(v) => v == u64_at(payload(frame@), 0),
                _ => false,
            }
        },
        frame@.len() >= 6 && kind_of(frame@) == 10 ==> if payload(frame@).len() < 8 {
            result is Truncated
        } else {
            match result {
                Fixed::Pong(v) => v == u64_at(payload(frame@), 0),
                _ => false,
            }
        },
        frame@.len() >= 6 && kind_of(frame@) == 13 ==> if payload(frame@).len() < 32 {
            result is Truncated
        } else {
            match result {
                Fixed::Challenge { nonce } => nonce@ == payload(frame@).subrange(0, 32),
                _ => false,
            }
        },
        frame@.len() >= 6 && kind_of(frame@) == 17 ==> if payload(frame@).len() < 9 {
            result is Truncated
        } else {
            match result {
                Fixed::Chunk { stream, seq, fin, data } => stream == u32_at(payload(frame@), 0)
                    && seq == u32_at(payload(frame@), 4)
                    && fin == (payload(frame@)[8] != 0)
                    && data@ == payload(frame@).subrange(9, payload(frame@).len() as int),
                _ => false,
            }
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert(le16(99u8, 0u8) == 99u16) by (bit_vector);
    assert(le16(0u8, 0u8) == 0u16) by (bit_vector);
    assert(le16(5u8, 1u8) == 261u16) by (bit_vector);
    assert(le16(18u8, 0u8) == 18u16) by (bit_vector);
    assert(le16(1u8, 0u8) == 1u16) by (bit_vector);
    assert(le16(15u8, 0u8) == 15u16) by (bit_vector);
    assert(le16(16u8, 0u8) == 16u16) by (bit_vector);
    assert(le16(6u8, 0u8) == 6u16) by (bit_vector);
    assert(le16(7u8, 0u8) == 7u16) by (bit_vector);
    assert(le16(8u8, 0u8) == 8u16) by (bit_vector);
    assert(le16(5u8, 0u8) == 5u16) by (bit_vector);
    assert(le16(9u8, 0u8) == 9u16) by (bit_vector);
    assert(le16(10u8, 0u8) == 10u16) by (bit_vector);
    assert(le16(17u8, 0u8) == 17u16) by (bit_vector);
    let short: [u8; 5] = [2, 0, 0, 0, 5];
    let r = decode_fixed(&short);
    assert(r is Truncated);
    let unknown: [u8; 6] = [2, 0, 0, 0, 99, 0];
    let r = decode_fixed(&unknown);
    assert(match r { Fixed::UnknownKind(k) => k == 99u16, _ => false });
    let zero: [u8; 6] = [2, 0, 0, 0, 0, 0];
    let r = decode_fixed(&zero);
    assert(match r { Fixed::UnknownKind(k) => k == 0u16, _ => false });
    let high: [u8; 6] = [2, 0, 0, 0, 5, 1];
    let r = decode_fixed(&high);
    assert(match r { Fixed::UnknownKind(k) => k == 261u16, _ => false });
    let past: [u8; 6] = [2, 0, 0, 0, 18, 0];
    let r = decode_fixed(&past);
    assert(match r { Fixed::UnknownKind(k) => k == 18u16, _ => false });
    let hello: [u8; 6] = [2, 0, 0, 0, 1, 0];
    let r = decode_fixed(&hello);
    assert(match r { Fixed::Strings(k) => k == 1u16, _ => false });
    let join: [u8; 6] = [2, 0, 0, 0, 15, 0];
    let r = decode_fixed(&join);
    assert(match r { Fixed::Strings(k) => k == 15u16, _ => false });
    let joined: [u8; 7] = [3, 0, 0, 0, 16, 0, 9];
    let r = decode_fixed(&joined);
    assert(r is Joined);
    let window_short: [u8; 13] = [9, 0, 0, 0, 6, 0, 7, 0, 0, 0, 0, 16, 0];
    let r = decode_fixed(&window_short);
    assert(r is Truncated);
    let window: [u8; 14] = [10, 0, 0, 0, 6, 0, 7, 0, 0, 0, 0, 16, 0, 0];
    let r = decode_fixed(&window);
    assert(payload(window@) =~= seq![7u8, 0, 0, 0, 0, 16, 0, 0]);
    assert(le32(7u8, 0u8, 0u8, 0u8) == 7u32) by (bit_vector);
    assert(le32(0u8, 16u8, 0u8, 0u8) == 4096u32) by (bit_vector);
    assert(match r { Fixed::Window { stream, credit } => stream == 7u32 && credit == 4096u32, _ => false });
    let close: [u8; 10] = [6, 0, 0, 0, 7, 0, 1, 2, 3, 4];
    let r = decode_fixed(&close);
    assert(payload(close@) =~= seq![1u8, 2, 3, 4]);
    assert(le32(1u8, 2u8, 3u8, 4u8) == 0x0403_0201u32) by (bit_vector);
    assert(match r { Fixed::Close { stream } => stream == 0x0403_0201u32, _ => false });
    let reset_short: [u8; 9] = [5, 0, 0, 0, 8, 0, 1, 2, 3];
    let r = decode_fixed(&reset_short);
    assert(r is Truncated);
    let data: [u8; 11] = [7, 0, 0, 0, 5, 0, 7, 0, 0, 0, 104];
    let r = decode_fixed(&data);
    assert(payload(data@) =~= seq![7u8, 0, 0, 0, 104]);
    assert(match r {
        Fixed::Data { stream, data } => stream == 7u32 && data@ =~= seq![104u8],
        _ => false,
    });
    let empty_data: [u8; 10] = [6, 0, 0, 0, 5, 0, 7, 0, 0, 0];
    let r = decode_fixed(&empty_data);
    assert(match r { Fixed::Data { stream: _, data } => data@.len() == 0, _ => false });
    let ping: [u8; 14] = [10, 0, 0, 0, 9, 0, 42, 0, 0, 0, 0, 0, 0, 1];
    let r = decode_fixed(&ping);
    assert(payload(ping@) =~= seq![42u8, 0, 0, 0, 0, 0, 0, 1]);
    assert(le64(42u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 1u8) == 0x0100_0000_0000_002au64) by (bit_vector);
    assert(match r { Fixed::Ping(v) => v == 0x0100_0000_0000_002au64, _ => false });
    let pong_short: [u8; 13] = [9, 0, 0, 0, 10, 0, 42, 0, 0, 0, 0, 0, 0];
    let r = decode_fixed(&pong_short);
    assert(r is Truncated);
    let chunk: [u8; 15] = [11, 0, 0, 0, 17, 0, 7, 0, 0, 0, 9, 0, 0, 0, 2];
    let r = decode_fixed(&chunk);
    assert(payload(chunk@) =~= seq![7u8, 0, 0, 0, 9, 0, 0, 0, 2]);
    assert(le32(9u8, 0u8, 0u8, 0u8) == 9u32) by (bit_vector);
    assert(match r {
        Fixed::Chunk { stream, seq, fin, data } => stream == 7u32 && seq == 9u32 && fin && data@.len() == 0,
        _ => false,
    });
    let chunk_short: [u8; 14] = [10, 0, 0, 0, 17, 0, 7, 0, 0, 0, 9, 0, 0, 0];
    let r = decode_fixed(&chunk_short);
    assert(r is Truncated);
    let mut challenge: [u8; 39] = [1; 39];
    challenge[4] = 13;
    challenge[5] = 0;
    let r = decode_fixed(&challenge);
    assert(le16(13u8, 0u8) == 13u16) by (bit_vector);
    assert(match r { Fixed::Challenge { nonce } => nonce@[0] == 1u8 && nonce@[31] == 1u8, _ => false });
    let mut challenge_short: [u8; 37] = [1; 37];
    challenge_short[4] = 13;
    challenge_short[5] = 0;
    let r = decode_fixed(&challenge_short);
    assert(le16(13u8, 0u8) == 13u16) by (bit_vector);
    assert(r is Truncated);
}

}
