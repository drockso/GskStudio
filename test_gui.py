"""Run Studio tests against two local UDP fixtures."""
import os
import subprocess
import sys
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent / "tests"))
from cnc_fixture import Cnc

with Cnc() as cnc, Cnc() as data:
    sample = {"/user/NCDATA/param.par": b"PRMV" + bytes(1800),
              "/user/NCDATA/TOFF.CMP": b"offsets",
              "/user/NCDATA/WOFF.WMP": b"pitch",
              "/user/NCDATA/unrelated.txt": b"ignore"}
    data.files.update(sample)
    subprocess.run(["cargo", "test", "--release", "--locked", "--", "--include-ignored"],
                   env=dict(os.environ, GSK_TEST_PORT=str(cnc.port), GSK_DATA_PORT=str(data.port)), check=True)
    assert not cnc.handles and not data.handles
    assert data.files == sample
