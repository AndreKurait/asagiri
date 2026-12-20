#!/usr/bin/env python3
"""Generates crates/asagiri/linux-hot-text.ld: the engine functions the Docker
daemon runs from start to rest and through a container run, kept together.

Linux maps an executable's pages in 64 KiB fault-around blocks, so every hot
function scattered through the engine's text pulls 64 KiB into VmRSS. The
generated script names the functions perf.py's workload runs, so GNU ld puts
them in one output section (`.text.hot_daemon`) ahead of everything else
(linux-cold-text.ld groups cold subsystems behind it). See "Hot text layout"
in docs/performance.md for why; to regenerate, on Linux, as root:

  1. Fault-around off, so a text page is resident only when it ran:
       echo 4096 > /sys/kernel/debug/fault_around_bytes
  2. Build the engine as CI does (scripts/ci/build-linux.sh), start it as
     root (`ASAGIRI_SOCKET=/tmp/e.sock asagiri daemon`), run perf.py's
     workload against it (`perf.py bench --base /tmp/e.sock:PID --head
     /tmp/e.sock:PID --runs 50 --out /tmp/r.json`: the same engine twice
     is fine here), then, while it still runs:
       scripts/linux-hot-text.py record --pid PID --out pages.json
  3. Exact functions: a resident page also holds functions that did not
     run. Write the probe layout, which gives every function on a resident
     page a page of its own, build with it in place of the hot script, and
     repeat step 2 with that engine:
       scripts/linux-hot-text.py probe ENGINE pages.json > /tmp/probe.ld
       cp /tmp/probe.ld crates/asagiri/linux-hot-text.ld   (then build, run, record -> probe.json)
  4. scripts/linux-hot-text.py generate --note "..." PROBE_ENGINE probe.json > crates/asagiri/linux-hot-text.ld
     (generate on a normal engine and pages.json also works, page-granular)

Patterns wildcard what a toolchain or dependency bump changes in a symbol
name (v0 crate disambiguators `Cs<hash>_`, back references `B<n>_`, LLVM's
`.llvm.<n>` suffix), so the list keeps matching; a pattern that matches
nothing costs nothing. Standard library only."""

import argparse
import json
import os
import struct
import sys

PAGE = 4096
B62 = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"


# ---------------------------------------------------------------- ELF reading

class Elf:
    def __init__(self, path):
        self.data = open(path, "rb").read()
        d = self.data
        if d[:4] != b"\x7fELF" or d[4] != 2 or d[5] != 1:
            raise SystemExit(f"{path}: not a little-endian ELF64 file")
        (self.phoff, self.shoff) = struct.unpack_from("<QQ", d, 0x20)
        (phentsize, phnum, shentsize, shnum, shstrndx) = struct.unpack_from("<HHHHH", d, 0x36)
        self.phdrs = []
        for i in range(phnum):
            p_type, p_flags, p_offset, p_vaddr, _, p_filesz, p_memsz, _ = struct.unpack_from("<IIQQQQQQ", d, self.phoff + i * phentsize)
            self.phdrs.append((p_type, p_flags, p_offset, p_vaddr, p_filesz, p_memsz))
        self.sections = []
        for i in range(shnum):
            f = struct.unpack_from("<IIQQQQIIQQ", d, self.shoff + i * shentsize)
            self.sections.append({"name_off": f[0], "type": f[1], "flags": f[2], "addr": f[3], "offset": f[4],
                                  "size": f[5], "link": f[6], "entsize": f[9]})
        shstr = self.sections[shstrndx]
        for s in self.sections:
            s["name"] = self.cstr(shstr["offset"] + s["name_off"])

    def cstr(self, off):
        end = self.data.index(b"\0", off)
        return self.data[off:end].decode("utf-8", "replace")

    def section(self, name):
        return next((s for s in self.sections if s["name"] == name), None)

    def functions(self):
        """(address, size, name, output section) of every sized function symbol."""
        symtab = self.section(".symtab")
        if symtab is None:
            raise SystemExit("no .symtab: the engine must keep its symbols (strip = \"debuginfo\")")
        strtab = self.sections[symtab["link"]]
        out = []
        for i in range(symtab["size"] // 24):
            name_off, info, _, shndx, value, size = struct.unpack_from("<IBBHQQ", self.data, symtab["offset"] + i * 24)
            if info & 0xF != 2 or size == 0 or shndx == 0 or shndx >= len(self.sections):
                continue
            out.append((value, size, self.cstr(strtab["offset"] + name_off), self.sections[shndx]["name"]))
        out.sort()
        return out

    def file_to_vaddr(self, off):
        for p_type, _, p_offset, p_vaddr, p_filesz, _ in self.phdrs:
            if p_type == 1 and p_offset <= off < p_offset + p_filesz:
                return p_vaddr + (off - p_offset)
        return None


# ------------------------------------------------------------- v0 symbol globs

class V0:
    """Walks a v0 mangled name (https://doc.rust-lang.org/rustc/symbol-mangling/v0.html)
    and rewrites the parts a rebuild may change into `*`."""

    def __init__(self, s):
        self.s, self.i, self.out = s, 0, []

    def peek(self):
        return self.s[self.i] if self.i < len(self.s) else ""

    def take(self, n=1):
        t = self.s[self.i:self.i + n]
        if len(t) != n:
            raise ValueError("truncated")
        self.i += n
        return t

    def emit(self, t):
        self.out.append(t)

    def b62(self):
        start = self.i
        while self.peek() and self.peek() != "_":
            if self.peek() not in B62:
                raise ValueError("bad base-62 number")
            self.i += 1
        self.take()
        return self.s[start:self.i]

    def decimal(self):
        start = self.i
        if self.peek() == "0":  # no leading zeros: "0" is a whole number
            self.i += 1
        else:
            while self.peek().isdigit():
                self.i += 1
        if start == self.i:
            raise ValueError("expected a decimal number")
        return self.s[start:self.i]

    def ident(self, keep_disambiguator=True):
        if self.peek() == "s":
            self.take()
            n = self.b62()
            self.emit("s" + n if keep_disambiguator else "s*_")
        self.undisambiguated()

    def undisambiguated(self):
        u = ""
        if self.peek() == "u":
            u = self.take()
        n = self.decimal()
        sep = ""
        if self.peek() == "_":
            sep = self.take()
        body = self.take(int(n))
        self.emit(u + n + sep + body)

    def path(self):
        c = self.take()
        if c == "C":
            self.emit("C")
            self.ident(keep_disambiguator=False)  # the crate hash
        elif c == "M":
            self.emit("M")
            self.impl_path()
            self.type()
        elif c == "X":
            self.emit("X")
            self.impl_path()
            self.type()
            self.path()
        elif c == "Y":
            self.emit("Y")
            self.type()
            self.path()
        elif c == "N":
            ns = self.take()
            self.emit("N" + ns)
            self.path()
            self.ident()
        elif c == "I":
            self.emit("I")
            self.path()
            while self.peek() != "E":
                self.generic_arg()
            self.emit(self.take())
        elif c == "B":
            self.backref()
        else:
            raise ValueError(f"unknown path tag {c!r}")

    def backref(self):
        self.b62()
        self.emit("B*_")

    def impl_path(self):
        if self.peek() == "s":
            self.take()
            self.emit("s" + self.b62())
        self.path()

    def generic_arg(self):
        c = self.peek()
        if c == "L":
            self.take()
            self.emit("L" + self.b62())
        elif c == "K":
            self.take()
            self.emit("K")
            self.const()
        else:
            self.type()

    BASIC = set("abcdefhijlmnopstuvxyz")

    def type(self):
        c = self.peek()
        if c in self.BASIC:
            self.emit(self.take())
        elif c in "CMXYNI":
            self.path()
        elif c == "B":
            self.take()
            self.backref()
        elif c == "A":
            self.emit(self.take())
            self.type()
            self.const()
        elif c in "SPO":
            self.emit(self.take())
            self.type()
        elif c == "T":
            self.emit(self.take())
            while self.peek() != "E":
                self.type()
            self.emit(self.take())
        elif c in "RQ":
            self.emit(self.take())
            if self.peek() == "L":
                self.take()
                self.emit("L" + self.b62())
            self.type()
        elif c == "F":
            self.emit(self.take())
            self.binder()
            if self.peek() == "U":
                self.emit(self.take())
            if self.peek() == "K":
                self.emit(self.take())
                if self.peek() == "C":
                    self.emit(self.take())
                else:
                    self.undisambiguated()
            while self.peek() != "E":
                self.type()
            self.emit(self.take())
            self.type()
        elif c == "D":
            self.emit(self.take())
            self.binder()
            while self.peek() != "E":
                self.path()
                while self.peek() == "p":
                    self.emit(self.take())
                    self.undisambiguated()
                    self.type()
            self.emit(self.take())
            self.emit("L" + (self.take() and self.b62()))
        else:
            raise ValueError(f"unknown type tag {c!r}")

    def binder(self):
        if self.peek() == "G":
            self.take()
            self.emit("G" + self.b62())

    def const(self):
        c = self.peek()
        if c == "B":
            self.take()
            self.backref()
        elif c == "p":
            self.emit(self.take())
        else:
            self.type()
            if self.peek() == "n":
                self.emit(self.take())
            start = self.i
            while self.peek() and self.peek() != "_":
                self.i += 1
            self.take()
            self.emit(self.s[start:self.i])

    def glob(self):
        if not self.s.startswith("_R"):
            raise ValueError("not v0")
        self.i = 2
        self.emit("_R")
        if self.peek().isdigit():
            self.emit(self.decimal())
        self.path()
        if self.i < len(self.s) and self.peek() != ".":
            self.emit("*")  # the instantiating crate (a crate root or a back reference)
            while self.i < len(self.s) and self.peek() != ".":
                self.i += 1
        if self.i < len(self.s):
            self.emit("*")  # .llvm.<hash> and other suffixes
        g = "".join(self.out)
        while "**" in g:
            g = g.replace("**", "*")
        return g


def section_pattern(name):
    """The input-section glob for a function symbol (after `.text.`, or
    `.text.unlikely.` where LLVM put a cold-marked function), or None for
    names that are not stable across builds."""
    if name.startswith("OUTLINED_FUNCTION_") or not name:
        return None
    if name.startswith("_R"):
        try:
            g = V0(name).glob()
        except (ValueError, IndexError):
            return None
        return g
    if any(c in name for c in "*?[]() \t"):
        return None
    base = name.split(".llvm.", 1)[0]
    return base + ("*" if base != name else "")


# ----------------------------------------------------------- touched pages

def record(args):
    exe = os.path.realpath(args.exe or os.readlink(f"/proc/{args.pid}/exe"))
    elf = Elf(exe)
    pages = set()
    with open(f"/proc/{args.pid}/pagemap", "rb") as pm:
        for line in open(f"/proc/{args.pid}/maps"):
            f = line.split()
            if len(f) < 6 or os.path.realpath(f[5]) != exe or "x" not in f[1]:
                continue
            lo, hi = (int(x, 16) for x in f[0].split("-"))
            off = int(f[2], 16)
            pm.seek((lo // PAGE) * 8)
            raw = pm.read(((hi - lo) // PAGE) * 8)
            for i in range(len(raw) // 8):
                if int.from_bytes(raw[i * 8:i * 8 + 8], "little") >> 63:
                    v = elf.file_to_vaddr(off + i * PAGE)
                    if v is not None:
                        pages.add(v)
    fa = None
    try:
        fa = int(open("/sys/kernel/debug/fault_around_bytes").read())
    except OSError:
        pass
    json.dump({"exe": exe, "fault_around_bytes": fa, "pages": sorted(pages)}, open(args.out, "w"))
    print(f"{len(pages)} executable pages resident in {exe} (fault_around_bytes={fa})", file=sys.stderr)


def load_pages(paths):
    pages = set()
    for p in paths:
        r = json.load(open(p))
        if r.get("fault_around_bytes") not in (None, PAGE):
            print(f"warning: {p} was recorded with fault_around_bytes={r['fault_around_bytes']}", file=sys.stderr)
        pages.update(r["pages"])
    return pages


def touched(funcs, pages, probe_only):
    """Functions with a resident page. With probe_only, only those in the
    probe section, where every function starts on a page of its own."""
    hot = []
    for addr, size, name, sec in funcs:
        if probe_only and sec != ".text.hot_probe":
            continue
        first, last = addr // PAGE, (addr + size - 1) // PAGE
        if any(p * PAGE in pages for p in range(first, last + 1)):
            hot.append((addr, size, name, sec))
    return hot


def probe(args):
    funcs = Elf(args.engine).functions()
    hot = touched(funcs, load_pages(args.pages), False)
    names = sorted({n for _, _, n, s in hot if s.startswith(".text") and not n.startswith("OUTLINED_FUNCTION_")})
    print("/* Probe layout (scripts/linux-hot-text.py probe): every candidate on a page of its own. */")
    print("SECTIONS {\n  .text.hot_probe : SUBALIGN(4096) {")
    for n in names:
        print(f"    *(.text.{n} .text.unlikely.{n})")
    print("  }\n}\nINSERT BEFORE .text;")
    print(f"{len(names)} candidate functions, {sum(s for _, s, _, _ in hot)} bytes", file=sys.stderr)


def generate(args):
    elf = Elf(args.engine)
    funcs = elf.functions()
    probed = any(s == ".text.hot_probe" for _, _, _, s in funcs)
    hot = touched(funcs, load_pages(args.pages), probed)
    pats, skipped = set(), 0
    for _, _, name, _ in hot:
        p = section_pattern(name)
        if p is None:
            skipped += 1
        else:
            pats.add(p)
    print("/* Generated by scripts/linux-hot-text.py from perf.py's daemon workload; do not edit.")
    print(f" * {len(pats)} patterns from {len(hot)} functions ({sum(s for _, s, _, _ in hot)} bytes)"
          f"{' found with the probe layout' if probed else ' on resident pages'}; {skipped} without a stable name.")
    if args.note:
        print(f" * Recorded on: {args.note}")
    print(" * Regenerate as scripts/linux-hot-text.py describes. */")
    print("SECTIONS {\n  .text.hot_daemon : {")
    for p in sorted(pats):
        print(f"    *(.text.{p} .text.unlikely.{p})")
    print("  }\n}\nINSERT BEFORE .text;")
    print(f"{len(pats)} patterns, {len(hot)} functions, {skipped} skipped", file=sys.stderr)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("record", help="resident executable pages of a running engine (Linux, root)")
    r.add_argument("--pid", type=int, required=True)
    r.add_argument("--exe")
    r.add_argument("--out", required=True)
    for name in ("probe", "generate"):
        g = sub.add_parser(name)
        g.add_argument("engine", help="the engine binary the pages were recorded from")
        g.add_argument("pages", nargs="+", help="record output(s)")
        if name == "generate":
            g.add_argument("--note", help="where the pages were recorded (written into the header)")
    a = ap.parse_args()
    {"record": record, "probe": probe, "generate": generate}[a.cmd](a)


if __name__ == "__main__":
    main()
