#!/usr/bin/python3 -I
"""Build the isolated one-transfer SERVICE tool alongside l400-ptf-create."""
import argparse
import os
from pathlib import Path
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
RUNTIME = ROOT / "scripts/runtime"
MODULES = (ROOT / "l400-ptf-server/l400_ptf_service.py", RUNTIME / "l400_ptf_signature.py",
           RUNTIME / "l400_ptf_payload.py", RUNTIME / "l400_system_image.py")


def build(destination):
    with tempfile.TemporaryDirectory(dir=destination.parent) as stage:
        tmp = Path(stage) / "service"
        with tmp.open("xb") as output:
            output.write(b"#!/usr/bin/python3 -I\n")
            with zipfile.ZipFile(output, mode="w") as archive:
                archive.writestr(zipfile.ZipInfo("__main__.py"),
                                 b"from l400_ptf_service import main\nmain()\n")
                for path in MODULES:
                    archive.writestr(zipfile.ZipInfo(path.name), path.read_bytes())
            output.flush()
            os.fchmod(output.fileno(), 0o755)
            os.fsync(output.fileno())
        os.replace(tmp, destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    build(parser.parse_args().destination)
