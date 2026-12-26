#!/usr/bin/python3 -I
"""Build the isolated PTF or SAVSYS transfer tool for a maintenance station."""
import argparse
import os
from pathlib import Path
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
RUNTIME = ROOT / "scripts/runtime"
STATION = ROOT / "l400-ptf-server"
COMMON = (STATION / "l400_transfer.py", RUNTIME / "l400_ptf_signature.py", RUNTIME / "l400_system_image.py")
TOOLS = {
    "ptf": (STATION / "l400_ptf_service.py", RUNTIME / "l400_ptf_payload.py",
            STATION / "l400_ptf_github.py", STATION / "l400_github_http.py"),
    "savsys": (STATION / "l400_savsys_transfer.py",),
}


def build(destination, tool="ptf"):
    modules = TOOLS[tool]
    with tempfile.TemporaryDirectory(dir=destination.parent) as stage:
        tmp = Path(stage) / "service"
        with tmp.open("xb") as output:
            output.write(b"#!/usr/bin/python3 -I\n")
            with zipfile.ZipFile(output, mode="w") as archive:
                archive.writestr(zipfile.ZipInfo("__main__.py"),
                                 f"from {modules[0].stem} import main\nmain()\n".encode("ascii"))
                for path in (*modules, *COMMON):
                    archive.writestr(zipfile.ZipInfo(path.name), path.read_bytes())
            output.flush()
            os.fchmod(output.fileno(), 0o755)
            os.fsync(output.fileno())
        os.replace(tmp, destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--tool", choices=TOOLS, default="ptf")
    args = parser.parse_args()
    build(args.destination, args.tool)
