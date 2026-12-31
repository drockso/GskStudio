"""GSKRM test double. No connection to an external controller."""
import socketserver
import struct
import threading
import subprocess


class Handler(socketserver.StreamRequestHandler):
    def handle(self):
        self.connection.settimeout(3)
        f = self.rfile
        assert len(f.read(20)) == 20
        self.wfile.write(bytes.fromhex("93 00 0b 00 00 64 0c c8 0c 00 00 00 bf 03 00 55 aa"))
        while header := f.read(4):
            request = f.read(int.from_bytes(header[2:], "little") + 2)
            assert request[-2:] == b"\x55\xaa"
            op, args = request[8], request[9:-2]
            reply = self.server.dispatch(op, args)
            if reply is None:
                return
            status, data = reply
            self.wfile.write(bytes([147, 0, 11+len(data), 0, 156, 100, 30, 200, 30, 23,
                                    16, 1, op, status, 0])+data+b"\x55\xaa")


class RM(socketserver.TCPServer):
    def __init__(self):
        super().__init__(("127.0.0.1", 6000), Handler)
        self.macro = struct.pack("<fB", 2.5, 0)
        self.param, self.pitch, self.tools = 7, 42, {}
        self.offset_count = 32
        self.offset_error = None
        self.fault = None
        self.model = b"980MDiH"
        self.address = (777, 2)
        self.mask = 8
        self.program = b'O0002.CNC'
        self.writes = []
        self.k11 = 96
        self.errors = []

    def handle_error(self, request, client_address):
        self.errors.append(client_address)
        super().handle_error(request, client_address)

    def dispatch(self, op, args):
        if op in (0x20,0x12):
            return 0, struct.pack("<H",len(self.program))+self.program
        if op == 0xa5:
            if args == struct.pack("<HHH", ord("K"), 11, 1):
                return 0, args + bytes([self.k11, 167])
            assert args == struct.pack("<HHH", ord("K"), 0, 80)
            return 0, args + bytes(11) + bytes([self.k11, 128]) + bytes(67) + bytes([167])
        if op == 0xb0:
            assert args[:-1] == struct.pack("<HHH", ord("K"), 11, 1)
            self.writes.append((op, args))
            self.k11 = args[-1] ^ (2 if self.fault == "adjacent" else 0)
            if self.fault == "lost":
                return None
            return 0, b""
        if op == 0xa8:
            assert args==b"O0001.CNC"
            self.program=args
            return 0,b""
        if op == 0x22:
            if self.fault == "emergency":
                return 0, struct.pack("<I", 1)
            if self.model != b"980MDiH":
                return 0, bytes(4)
            return 3, b""
        if op == 0x50:
            assert args == b"\0\xf4\x01"
            return 0, self.macro
        if op == 0x30:
            assert args == struct.pack("<HB", *self.address)
            return 0, struct.pack("<i", self.param)
        if op == 0x61:
            assert args == b"\x02\0"
            return 0, struct.pack("<i", self.pitch)
        if op == 0x7a:
            assert args == bytes(1)
            return 0, struct.pack("<I", 3)
        if op == 0x72:
            assert args == bytes([0, 2, 0])
            return 0, struct.pack("<HI", 1, 200)
        if op in (0x76, 0x77):
            path, group, index = struct.unpack("<BHH", args)
            assert path == 0 and group == 2 and 1 <= index <= 3
            return 0, struct.pack("<I", index * 11) if op == 0x76 else bytes([1])
        if op == 0x41:
            if args == self.offset_error:
                return 4, b""
            assert len(args) == 5 and args[0] == 0 and 1 <= int.from_bytes(args[1:3], "little") <= 32 and max(args[3:]) < 2
            return 0, self.tools.get(args, bytes(4))
        if op in (0x51, 0x31, 0x42, 0x62):
            self.writes.append((op, args))
            if self.fault == "lost":
                return None
            if self.fault == "refused":
                return 4, b""
            if self.fault == "mismatch":
                return 0, b""
            if op == 0x51:
                assert args[:3] == b"\0\xf4\x01" and len(args) == 8
                self.macro = args[3:]
            elif op == 0x31:
                n, axis, mask, value = struct.unpack("<HBBi", args)
                assert (n, axis) == self.address
                if mask == 255:
                    self.param = value
                else:
                    assert mask == self.mask and value in (0, mask)
                    self.param = (self.param & ~mask) | value
                    if self.fault == "adjacent":
                        self.param ^= 1
            elif op == 0x42:
                assert len(args) == 9
                self.tools[args[:5]] = args[5:]
            else:
                n, self.pitch = struct.unpack("<Hi", args)
                assert n == 2
            return 0, b""
        return 0, {
            11: bytes([len(self.model)]) + self.model,
            10: bytes([1 if self.fault == "access" else 2]),
            0x81: struct.pack("<II", int(self.fault == "alarm"), 0),
            0x11: struct.pack("<I", 2 if self.fault == "running" else 1),
            0x40: struct.pack("<I", self.offset_count),
            0x60: struct.pack("<I", 8),
        }[op]


def exercise_changes(host, env, tmp, call, wait):
    with RM() as rm:
        thread = threading.Thread(target=rm.serve_forever, daemon=True)
        thread.start()
        try:
            subprocess.run([host, "--ignored", "changes_gui_loopback"], env=env, check=True)
            test(rm, tmp, call, wait)
            rm.fault = None
            for model, index, mask in [
                ("980MDc", 1, 2), ("980MDi", 1, 2), ("980TDc", 1, 1),
                ("980TTc", 1, 1), ("988T", 0, 4), ("988TA", 0, 4), ("988TC", 0, 4),
            ]:
                rm.model = model.encode("ascii")
                rm.param, rm.address, rm.mask = 128, (index, 0), mask
                before = len(rm.writes)
                subprocess.run([host, "--ignored", "changes_gui_loopback"],
                               env=dict(env, GSK_TEST_PARAM_MODEL=model), check=True)
                assert len(rm.writes) == before + 1 and rm.param == (128 | mask)
            count = len(rm.writes)
            data = dict(function="SetParamValue", index=777, axis=2)
            call("cnc_changes", "read", **data, fail=True)
            assert len(rm.writes) == count
            print("GUI parameter read, bit write and verification for 7 models, model mismatch blocked")
            rm.model = b"980MDiH"
            from cnc_fixture import Cnc
            with Cnc() as ladder:
                subprocess.run([host, "--ignored", "plc_gui_loopback"],
                               env=dict(env, GSK_TEST_CNC=str(ladder.port)), check=True)
                assert all(r[3] == 63 for r in ladder.requests)
            assert len(rm.writes) == count + 1 and rm.k11 == 64
            print("PLC GUI review, cancel, single K bit write, readback and audit OK")
        finally:
            rm.shutdown()
            thread.join()
        assert not rm.errors


def test(rm, tmp, call, wait):
    def data(action, **kw):
        return call("cnc_changes", action, **kw)

    def confirm(plan, fail=False):
        return data("confirm", token=plan["token"], fail=fail)

    m = dict(function="SetMacroValue", index=500)
    info = data("list")
    assert data("read", function="SetParamBitValue",index=777,axis=2)["bits_7_to_0"] == "00000111"
    assert len(info["functions"]) == 9 and not info["data_write_allowed"]
    assert data("history", source="GUI")["rows"][0]["observed"] == "1.25"
    assert data("read", **m)["current"] == 1.25
    assert len(rm.writes) == 1
    data("prepare", **m, value="0", fail=True)
    marker = tmp / "allow-data"
    marker.touch()
    assert not wait("data_write_allowed", True)["cnc_write_allowed"]
    data("prepare", function="SetMacroValue", index=1000, value="1", fail=True)
    data("prepare", function="SetParamBitValue", index=777, axis=2, bit=3, value="2", fail=True)
    data("prepare", function="SetToolOffsetL", index=33, value="1", fail=True)
    data("prepare", function="SetWormOffset", index=8, value="1", fail=True)
    stale = data("prepare", **m, value="0")
    marker.unlink()
    wait("data_write_allowed")
    marker.touch()
    wait("data_write_allowed", True)
    confirm(stale, True)
    assert len(rm.writes) == 1
    for reason in ("running", "emergency", "alarm", "access", "stale"):
        plan = data("prepare", **m, value="4.25")
        rm.fault = reason
        if reason == "stale":
            rm.macro = struct.pack("<fB", 22.5, 0)
        confirm(plan, True)
        rm.fault = None
        assert data("history", limit=1)["rows"][0]["status"] == "blocked"
        assert len(rm.writes) == 1
    for reason in ("mismatch", "lost", "refused"):
        plan = data("prepare", **m, value="4.25")
        rm.fault = reason
        n = len(rm.writes)
        confirm(plan, True)
        confirm(plan, True)
        assert len(rm.writes) == n + 1
        rm.fault = None
        expected = "mismatch" if reason == "mismatch" else "unconfirmed"
        assert data("history", limit=1)["rows"][0]["status"] == expected

    def change(function, index, value=None, **kw):
        if value is not None:
            kw["value"] = value
        plan = data("prepare", function=function, index=index, **kw)
        row = confirm(plan)
        assert row["source"] == "MCP" and row["status"] == "verified"
        assert row["target"]["kind"] == function
        confirm(plan, True)

    change("SetMacroValue", 500, "0")
    assert data("read", **m)["current"] == 0
    change("SetMacroEmpty", 500)
    assert data("read", **m)["current"] is None
    change("SetParamValue", 777, "117", axis=2)
    change("SetParamBitValue", 777, "1", axis=2, bit=3)
    assert rm.param == 125
    change("SetParamBitValue", 777, "0", axis=2, bit=3)
    assert rm.param == 117
    for i, name in enumerate(("SetToolOffsetL", "SetToolAbrL", "SetToolOffsetR", "SetToolAbrR")):
        change(name, 3, str(i + 0.125))
        assert rm.tools[bytes([0, 3, 0, i // 2, i % 2])] == struct.pack("<f", i + 0.125)
    change("SetWormOffset", 2, "-100")
    assert rm.pitch == -100
    rm.fault = "adjacent"
    confirm(data("prepare", function="SetParamBitValue", index=777, axis=2, bit=3, value="1"), True)
    bit = data("history", limit=1)["rows"][0]
    assert bit["status"] == "mismatch"
    assert (bit["raw_before"], bit["raw_expected"], bit["raw_observed"]) == ("117", "125", "124")
    rows = data("history", source="MCP")["rows"]
    assert len(rows) == 19 and len({r["id"] for r in rows}) == 19
    assert {r["target"]["kind"] for r in rows if r["status"] == "verified"} == set(info["functions"])
    marker.unlink()
    wait("data_write_allowed")
    print("GUI + MCP: all nine changes, independent permissions, guards, no retry and audit OK")
