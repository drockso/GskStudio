"""Offline x86 ABI check. No DLL loading, network, PLC addresses or device access.

Run from repository root with Python and Unicorn 2.1.4.
Only three short code ranges from the pinned GSKRM build are mapped.
An in-memory stub replaces the dispatcher. Values ? and ! are test markers,
not controller addresses. This does not model the CNC's interpretation.
"""
from hashlib import sha256
from pathlib import Path
from struct import pack, unpack
from zipfile import ZipFile

from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_PROT_EXEC, UC_PROT_READ, UC_PROT_WRITE
from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_ESP, UC_X86_REG_EIP

ARCHIVE = Path("target/research/GSKRM-x86-research-6c5dd2a.zip")
HASH = "81e04f08e4f512929b5412a6e7e57f159f262dd27e0f6230e602d16a51c1fa6d"
# In this build .text raw offset equals RVA.
BASE = 0x10000000
DISPATCH = BASE + 0x5040
RETURN = BASE + 0x9F00
STACK = 0x208000
MARKERS = 0x201000
WRAPPERS = {"Start": (0x9590, 0x95E7), "End": (0x95F0, 0x9647),
            "Data": (0x9650, 0x96EE)}


def machine(code):
    emu = Uc(UC_ARCH_X86, UC_MODE_32)
    emu.mem_map(0x200000, 0x10000, UC_PROT_READ | UC_PROT_WRITE)
    emu.mem_map(BASE + 0x9000, 4096, UC_PROT_READ | UC_PROT_EXEC)
    emu.mem_map(DISPATCH & ~4095, 4096, UC_PROT_READ | UC_PROT_EXEC)
    for start, end in WRAPPERS.values():
        emu.mem_write(BASE + start, code[start:end])
    # Never execute the dispatcher. Its page is a stop address only.
    return emu


def invoke(emu, name, markers, reply):
    start, _ = WRAPPERS[name]
    if markers:
        emu.mem_write(MARKERS, b"".join(markers))
    emu.mem_write(STACK, pack("<IIII", RETURN, 1, len(markers), MARKERS))
    emu.reg_write(UC_X86_REG_ESP, STACK)
    emu.emu_start(BASE + start, DISPATCH, count=3000)
    assert emu.reg_read(UC_X86_REG_EIP) == DISPATCH
    sp = emu.reg_read(UC_X86_REG_ESP)
    resume, handle, cmd, pointer, size, response = unpack("<6I", emu.mem_read(sp, 24))
    assert handle == 1 and size <= 12
    body = bytes(emu.mem_read(pointer, size)) if size else b""
    emu.mem_write(response, pack("<H", reply))
    emu.reg_write(UC_X86_REG_ESP, sp + 4)  # Simulate the dispatcher's ret.
    emu.emu_start(resume, RETURN, count=50)
    assert emu.reg_read(UC_X86_REG_EIP) == RETURN
    assert emu.reg_read(UC_X86_REG_EAX) == reply
    assert emu.reg_read(UC_X86_REG_ESP) == STACK + 4
    return cmd, body


def main():
    with ZipFile(ARCHIVE) as archive:
        code = archive.read("gskrm.dll")
    if sha256(code).hexdigest() != HASH:
        raise ValueError("This check is specific to the documented x86 build")
    if not __debug__:
        raise RuntimeError("Run without -O so assertions are active")
    emu = machine(code)
    assert invoke(emu, "Start", [], 0) == (8, b"")
    a = pack("<BBh", ord("?"), 3, 0x1234)
    b = pack("<BBh", ord("!"), 5, 0x2345)
    for records in [[], [a], [a], [b], [a, b], [b, a], [a, a], []]:
        expected = pack("<i", len(records)) + b"".join(records)
        for reply in [0, 4, 6, 16]:
            assert invoke(emu, "Data", records, reply) == (0xA4, expected)
        print("markers:", len(records), "body:", expected.hex(" "))
    assert invoke(emu, "End", [], 0) == (9, b"")
    print("34 offline calls passed. Dispatch and responses simulated.")


if __name__ == "__main__":
    main()
