use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// An ASCII decimal digit.
spec fn digit(b: u8) -> bool {
    b'0' <= b <= b'9'
}

// The UTF-8 bytes of `name` (what `str::as_bytes` returns).
spec fn utf8(name: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(name@)
}

// A USB device name: a nonempty run of digits (the bus), the first `-`, then
// only digits and dots (the port path).
spec fn usb_device(s: Seq<u8>) -> bool {
    exists|dash: int|
        0 < dash < s.len() && #[trigger] s[dash] == b'-'
            && (forall|i: int| 0 <= i < dash ==> digit(#[trigger] s[i]))
            && (forall|i: int| dash < i < s.len() ==> digit(#[trigger] s[i]) || s[i] == b'.')
}

fn is_usb_device(name: &str) -> (result: bool)
    ensures
        result == usb_device(utf8(name)),
        result ==> utf8(name).len() >= 2 && digit(utf8(name)[0]),
        result ==> forall|i: int| 0 <= i < utf8(name).len() ==> #[trigger] utf8(name)[i] != b':',
{
/* EXECUTABLE_BODY */
}

fn main() {
    let device = is_usb_device("1-2");
    proof {
        reveal_strlit("1-2");
        vstd::utf8::is_ascii_chars_encode_utf8("1-2"@);
        assert(utf8("1-2")[1] == b'-');
    }
    assert(device);
    let behind_hub = is_usb_device("3-1.4.2");
    proof {
        reveal_strlit("3-1.4.2");
        vstd::utf8::is_ascii_chars_encode_utf8("3-1.4.2"@);
        assert(utf8("3-1.4.2")[1] == b'-');
    }
    assert(behind_hub);
    let interface = is_usb_device("1-2:1.0");
    proof {
        reveal_strlit("1-2:1.0");
        vstd::utf8::is_ascii_chars_encode_utf8("1-2:1.0"@);
        assert(utf8("1-2:1.0")[3] == b':');
    }
    assert(!interface);
    let root_hub = is_usb_device("usb1");
    proof {
        reveal_strlit("usb1");
        vstd::utf8::is_ascii_chars_encode_utf8("usb1"@);
        assert(utf8("usb1")[0] == b'u');
    }
    assert(!root_hub);
    let net = is_usb_device("net");
    proof {
        reveal_strlit("net");
        vstd::utf8::is_ascii_chars_encode_utf8("net"@);
        assert(utf8("net")[0] == b'n');
    }
    assert(!net);
    let no_bus = is_usb_device("-2");
    proof {
        reveal_strlit("-2");
        vstd::utf8::is_ascii_chars_encode_utf8("-2"@);
        assert(utf8("-2")[0] == b'-');
    }
    assert(!no_bus);
    let empty = is_usb_device("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    // The bus number alone: no `-`.
    let digits = is_usb_device("12");
    proof {
        reveal_strlit("12");
        vstd::utf8::is_ascii_chars_encode_utf8("12"@);
    }
    assert(!digits);
}

}
