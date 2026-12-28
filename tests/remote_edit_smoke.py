"""Verify remote tab reads, writes and stale-version refusal on a local mock."""
import os
import subprocess
from cnc_fixture import Cnc

with Cnc() as cnc:
    path = "/user/NCPROG/O1006.CNC"
    cnc.files[path] = b"O1006\r\nM30"
    subprocess.run(
        ["cargo", "test", "--release", "--offline", "--locked", "--bin", "gsk-studio",
         "remote_editor_loopback", "--", "--ignored"],
        env=dict(os.environ, STUDIO_EDITOR_TEST_PORT=str(cnc.port)), check=True)
    assert cnc.files == {path: b"O1006\r\n(updated)\r\nM30"}
    assert sum(r[3] == 3 for r in cnc.requests) == 1
    assert not cnc.handles
