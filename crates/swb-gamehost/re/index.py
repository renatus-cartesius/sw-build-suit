#!/usr/bin/env python3
"""Cross-reference index of server64.exe, for finding hook targets.

Disassembles every function listed in the exception table (.pdata) and records:
  - refs:  target RVA -> [(function RVA, instruction RVA)] for RIP-relative operands
  - calls: target RVA -> [(function RVA, instruction RVA)] for direct calls and jumps
  - icalls: imported function name -> [(function RVA, instruction RVA)]
The index is written to out/gamehost/re/index.pkl. It is derived from the user's installed game
and must never be committed (out/ is ignored by git).

Usage:
  index.py build [server64.exe]
  index.py str TEXT            functions that reference strings containing TEXT
  index.py callers RVA|IMPORT  functions that call the target
  index.py func RVA            the function containing RVA, disassembled
  index.py disp HEX [HEX...]   instructions whose memory operand has one of these displacements
  index.py vtables [TEXT] [SLOT]
                               vtables (MSVC RTTI) of classes whose name contains TEXT, with
                               their size in slots; with SLOT, the function in that slot
Needs: pip install capstone pefile
"""
import bisect
import os
import pickle
import sys
from collections import defaultdict

import capstone
import pefile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "../../.."))
OUT = os.path.join(ROOT, "out/gamehost/re")
DEFAULT_EXE = os.path.expanduser("~/.local/share/Steam/steamapps/common/Stormworks/server64.exe")


def load_pe(path):
    pe = pefile.PE(path)
    image = pe.get_memory_mapped_image()
    funcs = sorted((e.struct.BeginAddress, e.struct.EndAddress) for e in pe.DIRECTORY_ENTRY_EXCEPTION)
    imports = {}
    for d in pe.DIRECTORY_ENTRY_IMPORT:
        for i in d.imports:
            name = i.name.decode() if i.name else f"ord{i.ordinal}"
            imports[i.address - pe.OPTIONAL_HEADER.ImageBase] = f"{d.dll.decode()}!{name}"
    return pe, image, funcs, imports


def build(path):
    pe, image, funcs, imports = load_pe(path)
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
    md.detail = True
    refs, calls, icalls = defaultdict(list), defaultdict(list), defaultdict(list)
    for n, (start, end) in enumerate(funcs):
        code = image[start:end]
        for insn in md.disasm(code, start):
            for op in insn.operands:
                if op.type == capstone.x86.X86_OP_MEM and op.mem.base == capstone.x86.X86_REG_RIP:
                    target = insn.address + insn.size + op.mem.disp
                    if target in imports and insn.mnemonic in ("call", "jmp"):
                        icalls[imports[target]].append((start, insn.address))
                    else:
                        refs[target].append((start, insn.address))
                elif op.type == capstone.x86.X86_OP_IMM and insn.mnemonic in ("call", "jmp") and insn.group(
                    capstone.x86.X86_GRP_BRANCH_RELATIVE
                ):
                    calls[op.imm].append((start, insn.address))
        if n % 2000 == 0:
            print(f"{n}/{len(funcs)}", file=sys.stderr)
    os.makedirs(OUT, exist_ok=True)
    stamp = pe.FILE_HEADER.TimeDateStamp
    with open(os.path.join(OUT, "index.pkl"), "wb") as f:
        pickle.dump({"exe": path, "stamp": stamp, "funcs": funcs, "imports": imports, "refs": dict(refs),
                     "calls": dict(calls), "icalls": dict(icalls)}, f)
    print(f"indexed {len(funcs)} functions, stamp {stamp:x}")


def load_index():
    with open(os.path.join(OUT, "index.pkl"), "rb") as f:
        return pickle.load(f)


def strings(image, text):
    """RVAs of NUL-terminated ASCII strings containing text."""
    needle = text.encode()
    pos = image.find(needle)
    while pos != -1:
        s = pos
        while s > 0 and 32 <= image[s - 1] < 127:
            s -= 1
        e = image.find(b"\0", pos)
        yield s, image[s:e].decode(errors="replace")
        pos = image.find(needle, pos + 1)


def containing(funcs, rva):
    i = bisect.bisect_right(funcs, (rva, 1 << 62)) - 1
    if i >= 0 and funcs[i][0] <= rva < funcs[i][1]:
        return funcs[i]
    return None


def disasm(image, start, end, idx):
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
    md.detail = True
    for insn in md.disasm(image[start:end], start):
        note = ""
        for op in insn.operands:
            if op.type == capstone.x86.X86_OP_MEM and op.mem.base == capstone.x86.X86_REG_RIP:
                t = insn.address + insn.size + op.mem.disp
                if t in idx["imports"]:
                    note = idx["imports"][t]
                else:
                    e = image.find(b"\0", t, t + 120)
                    raw = image[t:e] if e != -1 else b""
                    if len(raw) >= 3 and all(32 <= c < 127 for c in raw):
                        note = repr(raw.decode())
        print(f"  {insn.address:08x}  {insn.mnemonic:6} {insn.op_str}" + (f"    ; {note}" if note else ""))


def vtables(pe, image):
    """(vtable RVA, class name, slot count) for every vtable with an RTTI complete object locator."""
    base = pe.OPTIONAL_HEADER.ImageBase
    rdata = next(x for x in pe.sections if x.Name.rstrip(b"\0") == b".rdata")
    lo, hi = rdata.VirtualAddress, rdata.VirtualAddress + rdata.Misc_VirtualSize
    text = next(x for x in pe.sections if x.Name.rstrip(b"\0") == b".text")
    tlo, thi = text.VirtualAddress, text.VirtualAddress + text.Misc_VirtualSize
    q = lambda r: int.from_bytes(image[r:r + 8], "little")
    d = lambda r: int.from_bytes(image[r:r + 4], "little")
    out = []
    for r in range(lo, hi - 16, 8):
        col = q(r) - base
        if not (lo <= col < hi) or d(col) != 1 or d(col + 20) != col:
            continue
        td = d(col + 12)
        name = image[td + 16:image.find(b"\0", td + 16)].decode(errors="replace")
        n = 0
        while lo <= r + 8 + n * 8 < hi and tlo <= q(r + 8 + n * 8) - base < thi:
            n += 1
        if n:
            out.append((r + 8, name, n, d(col + 4)))
    return out


def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else "help"
    if cmd == "build":
        build(sys.argv[2] if len(sys.argv) > 2 else DEFAULT_EXE)
        return
    idx = load_index()
    pe, image, funcs, _ = load_pe(idx["exe"])
    if cmd == "str":
        for s, text in strings(image, sys.argv[2]):
            users = idx["refs"].get(s, [])
            print(f"{s:08x} {text!r}: " + ", ".join(f"f{f:08x}@{a:08x}" for f, a in users))
    elif cmd == "callers":
        t = sys.argv[2]
        hits = idx["icalls"].get(t) if "!" in t else idx["calls"].get(int(t, 16), [])
        for f, a in hits or []:
            print(f"f{f:08x}@{a:08x}")
    elif cmd == "func":
        f = containing(funcs, int(sys.argv[2], 16))
        print(f"function {f[0]:08x}-{f[1]:08x}")
        disasm(image, f[0], f[1], idx)
    elif cmd == "disp":
        wanted = {int(x, 16) for x in sys.argv[2:]}
        md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
        md.detail = True
        for start, end in funcs:
            for insn in md.disasm(image[start:end], start):
                for op in insn.operands:
                    if op.type == capstone.x86.X86_OP_MEM and op.mem.base != capstone.x86.X86_REG_RIP \
                            and op.mem.disp in wanted:
                        print(f"f{start:08x}  {insn.address:08x}  {insn.mnemonic:6} {insn.op_str}")
                        break
    elif cmd == "vtables":
        text = sys.argv[2] if len(sys.argv) > 2 else ""
        slot = int(sys.argv[3], 0) if len(sys.argv) > 3 else None
        q = lambda r: int.from_bytes(image[r:r + 8], "little") - pe.OPTIONAL_HEADER.ImageBase
        for vt, name, n, off in vtables(pe, image):
            if text in name:
                extra = f" slot {slot}: {q(vt + slot * 8):08x}" if slot is not None and slot < n else ""
                print(f"{vt:08x} {n:4} slots  offset {off:#x}  {name}{extra}")
    else:
        print(__doc__)


if __name__ == "__main__":
    main()
