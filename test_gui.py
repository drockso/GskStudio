"""Run Studio tests against local UDP fixtures."""
import os
import subprocess
import sys
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent / "tests"))
from cnc_fixture import Cnc

with Cnc() as cnc, Cnc() as data, Cnc() as batch, Cnc(deny_stat=True, stat_error=0x801A) as denied, Cnc(open_error=True, open_code=0x8018) as busy, Cnc() as dirs, Cnc(deny_directory="/user/NCDATA", open_code=0x801A) as limited:
    for folder, name in [("NCDATA","param.par"),("NCPROG","O1006.CNC"),("LDFILE","TZB980MDi-A.LD2")]:
        dirs.files[f"/user/{folder}/{name}"]=name.encode()
    limited.files.update(dirs.files)
    busy.files["/user/NCPROG/O1006.CNC"] = b"original"
    batch.files["/user/NCPROG/O3010.CNC"] = b"old"
    sample = {"/user/NCDATA/param.par": b"PRMV" + bytes(1800),
              "/user/NCDATA/TOFF.CMP": b"offsets",
              "/user/NCDATA/WOFF.WMP": b"pitch",
              "/user/NCDATA/unrelated.txt": b"ignore"}
    data.files.update(sample)
    denied.files.update(sample)
    subprocess.run(["cargo", "test", "--release", "--locked", "--", "--include-ignored"],
                   env=dict(os.environ,GSK_DIR_PORT=str(dirs.port),GSK_LIMITED_PORT=str(limited.port), GSK_BUSY_PORT=str(busy.port), GSK_DENIED_PORT=str(denied.port), GSK_TEST_PORT=str(cnc.port), GSK_BATCH_PORT=str(batch.port), GSK_DATA_PORT=str(data.port)), check=True)
    assert not cnc.handles and not data.handles
    assert data.files == sample
    assert denied.files == sample and not denied.handles
    assert busy.files == {"/user/NCPROG/O1006.CNC": b"original"} and not busy.handles
    assert not limited.handles and not dirs.handles
    assert len(dirs.files)==3 and all(data == b"test replacement" for data in dirs.files.values())
    assert not batch.handles
    assert batch.files == {"/user/NCPROG/O3010.CNC": b"O3010\nM30",
                           "/user/NCPROG/O3011.CNC": b"O3011\nM30"}
