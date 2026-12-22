use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// A `..` component starts at `i`: two dots between slashes or the path's
// ends (what `Path::components` yields as `ParentDir` on Unix).
spec fn dotdot_at(s: Seq<u8>, i: int) -> bool {
    &&& 0 <= i && i + 1 < s.len()
    &&& s[i] == 0x2eu8 && s[i + 1] == 0x2eu8
    &&& i == 0 || s[i - 1] == 0x2fu8
    &&& i + 2 == s.len() || s[i + 2] == 0x2fu8
}

spec fn has_parent(s: Seq<u8>) -> bool {
    exists|i: int| dotdot_at(s, i)
}

// "/dev/"
spec fn dev_dir() -> Seq<u8> {
    seq![0x2fu8, 0x64u8, 0x65u8, 0x76u8, 0x2fu8]
}

// "/var/lib/kubelet/"
spec fn kubelet_dir() -> Seq<u8> {
    seq![0x2fu8, 0x76u8, 0x61u8, 0x72u8, 0x2fu8, 0x6cu8, 0x69u8, 0x62u8, 0x2fu8,
        0x6bu8, 0x75u8, 0x62u8, 0x65u8, 0x6cu8, 0x65u8, 0x74u8, 0x2fu8]
}

// Strictly under `dir`: starts with it and is longer (`starts_with(dir) && != dir`).
spec fn under(s: Seq<u8>, dir: Seq<u8>) -> bool {
    s.len() > dir.len() && s.subrange(0, dir.len() as int) == dir
}

spec fn place(s: Seq<u8>) -> DevicePlace {
    if has_parent(s) {
        DevicePlace::Outside
    } else if under(s, dev_dir()) {
        DevicePlace::Dev
    } else if under(s, kubelet_dir()) {
        DevicePlace::Kubelet
    } else {
        DevicePlace::Outside
    }
}

fn device_path_place(path: &str) -> (result: DevicePlace)
    ensures
        result == place(utf8(path)),
        result == DevicePlace::Dev ==> under(utf8(path), dev_dir()) && !has_parent(utf8(path)),
        result == DevicePlace::Kubelet ==> under(utf8(path), kubelet_dir()) && !has_parent(utf8(path)),
        has_parent(utf8(path)) ==> result == DevicePlace::Outside,
        utf8(path) == dev_dir() ==> result == DevicePlace::Outside,
        utf8(path) == kubelet_dir() ==> result == DevicePlace::Outside,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let null = device_path_place("/dev/null");
    proof {
        reveal_strlit("/dev/null");
        vstd::utf8::is_ascii_chars_encode_utf8("/dev/null"@);
        let s = utf8("/dev/null");
        assert(s.subrange(0, 5) =~= dev_dir());
    }
    assert(null == DevicePlace::Dev);
    let dir = device_path_place("/dev/");
    proof {
        reveal_strlit("/dev/");
        vstd::utf8::is_ascii_chars_encode_utf8("/dev/"@);
        let s = utf8("/dev/");
        assert(s.subrange(0, 5) =~= dev_dir());
        assert(s.len() == 5);
    }
    assert(dir == DevicePlace::Outside);
    let up = device_path_place("/dev/../etc/passwd");
    proof {
        reveal_strlit("/dev/../etc/passwd");
        vstd::utf8::is_ascii_chars_encode_utf8("/dev/../etc/passwd"@);
        assert(dotdot_at(utf8("/dev/../etc/passwd"), 5));
    }
    assert(up == DevicePlace::Outside);
    let up_end = device_path_place("/dev/x/..");
    proof {
        reveal_strlit("/dev/x/..");
        vstd::utf8::is_ascii_chars_encode_utf8("/dev/x/.."@);
        assert(dotdot_at(utf8("/dev/x/.."), 7));
    }
    assert(up_end == DevicePlace::Outside);
    let dots = device_path_place("/dev/...");
    proof {
        reveal_strlit("/dev/...");
        vstd::utf8::is_ascii_chars_encode_utf8("/dev/..."@);
        let s = utf8("/dev/...");
        assert(s.subrange(0, 5) =~= dev_dir());
        assert(!dotdot_at(s, 5));
        assert(!dotdot_at(s, 6));
        assert(!has_parent(s));
    }
    assert(dots == DevicePlace::Dev);
    let etc = device_path_place("/etc/passwd");
    proof {
        reveal_strlit("/etc/passwd");
        vstd::utf8::is_ascii_chars_encode_utf8("/etc/passwd"@);
        let s = utf8("/etc/passwd");
        assert(s[1] != dev_dir()[1]);
        assert(s[1] != kubelet_dir()[1]);
    }
    assert(etc == DevicePlace::Outside);
    let sibling = device_path_place("/devx/null");
    proof {
        reveal_strlit("/devx/null");
        vstd::utf8::is_ascii_chars_encode_utf8("/devx/null"@);
        let s = utf8("/devx/null");
        assert(s[4] != dev_dir()[4]);
        assert(s[1] != kubelet_dir()[1]);
    }
    assert(sibling == DevicePlace::Outside);
    let csi = device_path_place("/var/lib/kubelet/plugins/x");
    proof {
        reveal_strlit("/var/lib/kubelet/plugins/x");
        vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/kubelet/plugins/x"@);
        let s = utf8("/var/lib/kubelet/plugins/x");
        assert(s[1] != dev_dir()[1]);
        assert(s.subrange(0, 17) =~= kubelet_dir());
    }
    assert(csi == DevicePlace::Kubelet);
    let kubelet = device_path_place("/var/lib/kubelet/");
    proof {
        reveal_strlit("/var/lib/kubelet/");
        vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/kubelet/"@);
        let s = utf8("/var/lib/kubelet/");
        assert(s[1] != dev_dir()[1]);
        assert(s.len() == 17);
    }
    assert(kubelet == DevicePlace::Outside);
    let empty = device_path_place("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(empty == DevicePlace::Outside);
}

}
