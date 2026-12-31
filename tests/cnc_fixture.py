"""Loopback fixture adapted from drockso/gsk-rust at ff059b8. See LICENSE.gsk-rust."""
import socket
import struct
import threading


def crc8(data):
    value = 0
    for byte in data:
        value ^= byte
        for _ in range(8):
            value = ((value << 1) ^ (7 if value & 128 else 0)) & 255
    return value


class Cnc:
    def __init__(self, **faults):
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.sock.bind(('127.0.0.1', 0))
        self.sock.settimeout(.05)
        self.port = self.sock.getsockname()[1]
        self.files, self.handles, self.requests, self.errors = {}, {}, [], []
        self.next_handle, self.cursor = 1, 0
        self.faults, self.dropped = faults, set()
        self.stop, self.writing = threading.Event(), threading.Event()
        self.thread = threading.Thread(target=self.run, daemon=True)

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *args):
        self.stop.set()
        self.thread.join(2)
        self.sock.close()
        assert not self.thread.is_alive()
        assert not self.errors, self.errors

    def run(self):
        try:
            while not self.stop.is_set():
                try:
                    packet, peer = self.sock.recvfrom(65536)
                except TimeoutError:
                    continue
                assert peer[0] == '127.0.0.1'
                assert packet[0] == crc8(packet[1:5])
                assert packet[2:5] == bytes([12, 100, 12])
                p = packet[5:]
                op = p[3]
                self.requests.append(bytes(p))
                r = bytearray(p[:4])
                r[3] |= 128
                if op == 63:
                    if p[4:] == bytes([0x13, 0, 0, 0]):
                        active = self.faults.get("active_ladder")
                        if active is None:
                            r[3] |= 64
                            r += struct.pack("<HH", 0x13, 0x8016)
                        else:
                            name = active.encode("ascii") + b"\0"
                            r += struct.pack("<HH", 0x13, len(name)) + name
                    else:
                        assert p[4:] == bytes([3, 0, 1, 0, 0])
                        r += p[4:]
                elif op == 5:
                    name = p[6:].split(b'\0')[0].decode('ascii')
                    del self.files[name]
                    r += p[4:6]
                elif op == 6:
                    name = p[6:].split(b'\0')[0].decode('ascii')
                    if name not in self.files or self.faults.get('deny_stat'):
                        r[3] |= 64
                        r += struct.pack('<H', self.faults.get('stat_error', 0x8016))
                    else:
                        data = bytearray(52)
                        struct.pack_into('<I', data, 8, 0x100600)
                        struct.pack_into('<I', data, 28, len(self.files[name]))
                        r += struct.pack('<H', len(data)) + data
                elif op in (1, 8):
                    mode = struct.unpack_from('<H', p, 4)[0]
                    name = p[8:].split(b'\0')[0].decode('ascii')
                    r += struct.pack('<H', mode)
                    if op == 1:
                        r += b'\0\0'
                    if (self.faults.get('open_error') and (mode == 0x1a or not self.faults.get('allow_read')) and name != self.faults.get('allow_open')) or name == self.faults.get('deny_directory'):
                        r[3] |= 64
                        r += struct.pack('<H', self.faults.get('open_code', 0x8006))
                    else:
                        handle = self.next_handle
                        self.next_handle += 1
                        self.handles[handle] = name
                        if mode == 0x1a:
                            self.files[name] = b''
                        elif mode == 0x11:
                            assert name in self.files
                        else:
                            assert mode == 0x100 and op == 8
                            self.cursor = 0
                        r += struct.pack('<H', handle)
                elif op in (2, 3):
                    handle, count, offset = struct.unpack_from('<HHI', p, 4)
                    name = self.handles[handle]
                    if op == 3:
                        self.writing.set()
                        assert count == len(p[12:]) and 0 < count <= 1024
                        old = self.files[name]
                        self.files[name] = old[:offset] + p[12:] + old[offset+count:]
                        r += p[4:12]
                        if self.faults.get('write_error'):
                            r[3] |= 64
                            r += struct.pack('<H', 0x8013)
                        if self.faults.get('bad_write_ack'):
                            struct.pack_into('<I', r, 8, offset + 1)
                    else:
                        data = self.files[name][offset:offset+count]
                        if self.faults.get('early_eof'):
                            data = b''
                        if not data:
                            r[3] |= 64
                            # Captured CNC EOF has stale count/offset. Deliberately reproduce it.
                            r += struct.pack('<HHIH', handle, count, 0x3d3d28, 0x8011)
                        else:
                            if self.faults.get('corrupt') and name != self.faults.get('allow_open'):
                                data = bytes([data[0] ^ 1]) + data[1:]
                            r += struct.pack('<HHI', handle, len(data), offset) + data
                            if self.faults.get('truncate_read'):
                                r = r[:-1]
                elif op in (4, 9):
                    handle = struct.unpack_from('<H', p, 4)[0]
                    del self.handles[handle]
                    r += p[4:6]
                    if self.faults.get('close_error'):
                        r[3] |= 64  # Native close error may have no error-code field.
                elif op == 10:
                    handle, count = struct.unpack_from('<HH', p, 4)
                    assert handle in self.handles and count == 1024
                    names = sorted(f for f in self.files if f.rsplit('/',1)[0] == self.handles[handle])[self.cursor:self.cursor+15]
                    self.cursor += len(names)
                    records = bytearray()
                    for path in names:
                        name = path.rsplit('/', 1)[-1].encode() + b'\0'
                        size = (24 + len(name) + 3) // 4 * 4
                        record = bytearray(size)
                        struct.pack_into('<III', record, 0, size, 0x100600, len(self.files[path]))
                        record[24:24+len(name)] = name
                        records += record
                    if self.faults.get('bad_dir') and records:
                        records[:4] = b'\xff' * 4
                    r += struct.pack('<HHH', handle, len(names), len(records)) + records
                else:
                    raise AssertionError(f'unexpected command {op}')

                if self.faults.get('drop_all') or self.faults.get('hold_write') and op == 3:
                    continue
                if op == self.faults.get('drop_once') and op not in self.dropped:
                    self.dropped.add(op)
                    continue
                response = bytes([1, 100, 12, packet[1], 12]) + r
                if self.faults.get('noise'):
                    stale = bytearray(response)
                    stale[5] ^= 1
                    self.sock.sendto(stale, peer)
                    wrong = bytearray(response)
                    wrong[3] ^= 1
                    self.sock.sendto(wrong, peer)
                    wrong = bytearray(response)
                    wrong[8] ^= 1
                    self.sock.sendto(wrong, peer)
                    self.sock.sendto(b'\x01\x64', peer)
                self.sock.sendto(response, peer)
        except BaseException as error:
            self.errors.append(repr(error))
