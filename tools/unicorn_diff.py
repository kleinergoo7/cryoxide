#!/usr/bin/env python3
"""Unicorn-based differential: original FUN_381c86c0 vs the C
reconstruction (analysis/reconstruction/adopt_mode_desc.c).

Executes the isolated authorized x86 function from
CryRenderD3D10.dll under Unicorn (UC_ARCH_X86, UC_MODE_32) with a real
PE image mapped at the Ghidra base, a private stack and a scratch block
for the descriptor structs. The display-mode seeder FUN_381c84f0 is
stubbed (its only role for this function is supplying the current
desktop mode) so the same Display inputs as the C oracle are used.

Acceptance: for every generated vector the 28-word output matches the
Python port of the C reconstruction (which the Rust port already
matches on 2,000 digest cases). Exit 0 only when all vectors match.

Usage: python3 tools/unicorn_diff.py [--vectors 200]
"""
import argparse
import os
import random
import struct
import sys

from unicorn import (
    Uc,
    UcError,
    UC_ARCH_X86,
    UC_MODE_32,
    UC_HOOK_CODE,
)
from unicorn.x86_const import (
    UC_X86_REG_ESP,
    UC_X86_REG_EIP,
    UC_X86_REG_EAX,
)

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DLL = os.path.join(
    os.path.dirname(ROOT), "extracted", "game", "Bin32", "CryRenderD3D10.dll"
)

# Ghidra addresses (image base 0x38000000 as recorded in the analysis).
# NOTE: these must be validated function ENTRIES in the current analysis
# (CryoxideByAddr output), not merely addresses mentioned in older
# reconstruction notes: 0x381c86c0 turned out to be mid-function in
# FUN_381c8230 in the current Ghidra database. Override with --func/--seed.
GHIDRA_BASE = 0x38000000
FUNC_ADOPT = 0x381C86C0
FUNC_SEED = 0x381C84F0

STACK = 0x20000000
STACK_SIZE = 0x100000
SCRATCH = 0x40000000
SCRATCH_SIZE = 0x10000
SENTINEL = 0x12345678
RET = SENTINEL


def load_pe(path):
    data = open(path, "rb").read()
    e_lfanew = struct.unpack_from("<I", data, 0x3C)[0]
    num_sections = struct.unpack_from("<H", data, e_lfanew + 6)[0]
    opt_size = struct.unpack_from("<H", data, e_lfanew + 20)[0]
    image_base = struct.unpack_from("<I", data, e_lfanew + 24 + 28)[0]
    size_of_image = struct.unpack_from("<I", data, e_lfanew + 24 + 56)[0]
    sections = []
    off = e_lfanew + 24 + opt_size
    for i in range(num_sections):
        vsize, va, raw_size, raw_ptr = struct.unpack_from("<IIII", data, off + 8)
        sections.append((va, vsize, raw_size, raw_ptr))
        off += 40
    return data, image_base, size_of_image, sections


class Harness:
    def __init__(self, dll_path, func=FUNC_ADOPT, seed=FUNC_SEED):
        self.func = func
        self.seed = seed
        data, image_base, size_of_image, sections = load_pe(dll_path)
        # Map at the PE's own image base: the raw bytes keep
        # base-relative references, so the image must sit where it was
        # linked. Ghidra addresses are translated by the same offset.
        self.base = image_base
        self.offset = image_base - GHIDRA_BASE
        self.uc = Uc(UC_ARCH_X86, UC_MODE_32)
        self.uc.mem_map(image_base, (size_of_image + 0xFFF) & ~0xFFF)
        for va, _vsize, raw_size, raw_ptr in sections:
            if raw_size:
                self.uc.mem_write(image_base + va, data[raw_ptr:raw_ptr + raw_size])
        self.uc.mem_map(STACK, STACK_SIZE)
        self.uc.mem_map(SCRATCH, SCRATCH_SIZE)
        self.done = False
        self.uc.hook_add(UC_HOOK_CODE, self._hook)
        self.seed_stub = True

    def _hook(self, uc, address, size, user):
        if address == self.seed + self.offset and self.seed_stub:
            esp = uc.reg_read(UC_X86_REG_ESP)
            ret = struct.unpack("<I", uc.mem_read(esp, 4))[0]
            arg = struct.unpack("<I", uc.mem_read(esp + 4, 4))[0]
            # Display mode the C oracle feeds: 1920x1080, refresh 0,
            # fmt 1, interval 0x1c.
            uc.mem_write(arg, struct.pack("<7I", 1920, 1080, 0, 1, 0x1C, 0, 0))
            uc.reg_write(UC_X86_REG_EIP, ret)
            uc.reg_write(UC_X86_REG_ESP, esp + 4)
            return
        if address == RET:
            self.done = True
            uc.emu_stop()

    def call_adopt(self, req, flags):
        uc = self.uc
        out = SCRATCH
        req_a = SCRATCH + 0x200
        fl_a = SCRATCH + 0x400
        uc.mem_write(out, b"\xcc" * (28 * 4))
        uc.mem_write(req_a, struct.pack("<28I", *req))
        uc.mem_write(fl_a, struct.pack("<17I", *flags))
        esp = STACK + STACK_SIZE - 0x100
        for v in (fl_a, req_a, out):  # cdecl: right-to-left
            esp -= 4
            uc.mem_write(esp, struct.pack("<I", v))
        esp -= 4
        uc.mem_write(esp, struct.pack("<I", RET))
        uc.reg_write(UC_X86_REG_ESP, esp)
        self.done = False
        try:
            uc.emu_start(self.func + self.offset, RET, count=200000)
        except UcError as e:
            raise SystemExit(f"unicorn error at 0x{uc.reg_read(UC_X86_REG_EIP):08x}: {e}")
        return list(struct.unpack("<28I", uc.mem_read(out, 28 * 4)))


def adopt_reference(d, req, flags):
    """Python port of analysis/reconstruction/adopt_mode_desc.c."""
    local_28, local_24, local_18 = d
    w = d[0]
    h = d[1]
    interval = d[2]
    out = [0] * 28
    f = flags
    out[0] = 0 if f[1] == 0 else req[0]
    out[1] = 0 if f[3] == 0 else req[1]
    out[0x12] = 1 if f[4] == 0 else req[0x12]
    out[2] = 0 if f[2] == 0 else req[2]
    out[0x16] = 0
    if f[7] == 0:
        if out[0x12] != 0:
            out[4], out[5] = 0x280, 0x1E0
            after_wh = True
        else:
            out[4] = w
            after_wh = False
    else:
        out[4] = req[4]
        h = req[5]
        after_wh = False
    if not after_wh:
        out[5] = h
    if f[8] != 0:
        interval = req[8]
    out[8] = interval
    out[0xD] = 0x20
    out[0xE] = 2 if f[9] == 0 else req[0xE]
    if f[10] == 0:
        out[0xB] = out[0xC] = 0
    else:
        out[0xB], out[0xC] = req[0xB], req[0xC]
    out[0x13] = 0 if f[11] == 0 else req[0x13]
    if f[12] == 0 and f[13] == 0:
        out[0x19], out[0x1A] = 1, 0x28
    else:
        out[0x19], out[0x1A] = req[0x19], req[0x1A]
    out[0x18] = 0 if f[14] == 0 else req[0x18]
    if f[15] == 0:
        out[6], out[7] = 0, 1
    else:
        out[6], out[7] = req[6], req[7]
    out[0x17] = 1 if f[16] == 0 else req[0x17]
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--vectors", type=int, default=200)
    ap.add_argument("--seed", type=int, default=7)
    ap.add_argument("--func", type=lambda v: int(v, 0), default=FUNC_ADOPT,
                    help="function entry VA (validate against the current TSV)")
    ap.add_argument("--seeder", type=lambda v: int(v, 0), default=FUNC_SEED)
    args = ap.parse_args()
    if not os.path.exists(DLL):
        raise SystemExit(f"missing {DLL}")
    h = Harness(DLL, args.func, args.seeder)
    rng = random.Random(args.seed)
    d = (1920, 1080, 0x1C)
    mismatched = 0
    for i in range(args.vectors):
        req = [rng.getrandbits(32) for _ in range(28)]
        flags = [rng.getrandbits(1) for _ in range(17)]
        got = h.call_adopt(req, flags)
        want = adopt_reference(d, req, flags)
        if got != want:
            mismatched += 1
            if mismatched <= 3:
                bad = [k for k in range(28) if got[k] != want[k]]
                print(f"MISMATCH vector {i}: fields {bad} got {[hex(got[k]) for k in bad]} want {[hex(want[k]) for k in bad]}")
    print(f"vectors={args.vectors} mismatched={mismatched}")
    sys.exit(0 if mismatched == 0 else 1)


if __name__ == "__main__":
    main()
