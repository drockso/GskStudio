"""Run with python -B tests/reload_smoke.py. Uses only IPv4 loopback."""
import os
import socket
import subprocess
import threading
from cnc_fixture import Cnc

path = "/user/NCPROG/O1006.CNC"


def emulate(listener, cnc, events):
    peer, _ = listener.accept()
    with peer, peer.makefile("rb") as stream:
        peer.settimeout(4)
        assert len(stream.read(20)) == 20
        peer.sendall(bytes.fromhex("93 00 0b 00 00 64 0c c8 0c 00 00 00 bf 03 00 55 aa"))
        name = b"O1006.CNC"
        pending = None
        while header := stream.read(4):
            request = stream.read(int.from_bytes(header[2:], "little") + 2)
            op = request[8]
            status = 0
            if op in (0x20,0x22):
                status, data = 3, b""
            elif op == 0xaa:
                data = (4+len(name)).to_bytes(2,"little") + bytes(4) + name
            elif op == 0xa8:
                target=request[9:-2]
                if not events:
                    assert target == b"O8999.CNC" and cnc.files[path] == b"original"
                else:
                    assert target == b"O1006.CNC" and cnc.files[path] == b"O1006\nM30"
                    assert not cnc.handles and any(p[3] == 2 for p in cnc.requests)
                status = 0x10 if not events else 0
                pending = target
                events.append(target)
                data = b""
            elif op == 0x11 and pending:
                name, pending = pending, None
                cnc.faults["open_error"] = name == b"O1006.CNC"
                data = bytes([1,0,0,0])
            elif op == 0x12:
                data = len(name).to_bytes(2, "little") + name
            else:
                data = {11:b"\x07980MDiH",10:b"\x02",0x22:bytes(4),0x81:bytes(8),0x11:b"\x01\0\0\0"}[op]
            peer.sendall(bytes([147,0,11+len(data),0,156,100,30,200,30,23,16,1,op,status,0])+data+b"\x55\xaa")
    events.append("done")


with socket.socket() as listener:
    listener.bind(("127.0.0.1",6000))
    listener.listen()
    park = b"%\r\nO8999\r\nM30\r\n%\r\n"
    for corrupt,existing in [(False,None),(False,park),(False,b"preserve"),(False,b"x"*len(park)),(True,park)]:
        collision = existing not in (None,park)
        with Cnc(open_error=True,allow_read=True,allow_open="/user/NCPROG/O8999.CNC",open_code=0x8018,corrupt=corrupt) as cnc:
            cnc.files[path] = b"original"
            if existing is not None:
                cnc.files["/user/NCPROG/O8999.CNC"] = existing
            events = []
            thread = threading.Thread(target=emulate,args=(listener,cnc,events),daemon=True)
            thread.start()
            subprocess.run(["cargo","test","--release","--offline","--locked","--bin","gsk-studio","reload_loopback","--","--ignored"],
                env=dict(os.environ,GSK_RELOAD_PORT=str(cnc.port),GSK_EDITOR_RELOAD=str(int(not corrupt)),GSK_CORRUPT=str(int(corrupt)),GSK_COLLISION=str(int(collision))),check=True)
            thread.join(5)
            assert cnc.files["/user/NCPROG/O8999.CNC"] == (existing or b"%\r\nO8999\r\nM30\r\n%\r\n")
            if collision:
                assert events == ["done"] and cnc.files[path] == b"original"
                continue
            assert events == ([b"O8999.CNC","done"] if corrupt else [b"O8999.CNC",b"O1006.CNC","done"]), events
