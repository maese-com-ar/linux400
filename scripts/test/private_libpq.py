"""Build the standalone SQL tests against the exact client supplied by the lab image."""
import hashlib
import io
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

from test_workspace import artifacts, libtest

LIBRARY = "/usr/lib/x86_64-linux-gnu/libpq.so.5"


def bundle(image, destination):
    with tempfile.TemporaryDirectory(prefix="l400-pq-") as folder:
        root = Path(folder)
        sdk = root / "libpq.so.5"
        with sdk.open("xb") as library:
            subprocess.run(["docker", "run", "--rm", "--pull=never", "--network", "none",
                            "--cap-drop", "ALL", "--user", "postgres", "--security-opt", "no-new-privileges",
                            "--read-only", "--entrypoint", "/bin/cat", image, LIBRARY],
                           check=True, timeout=60, stdout=library)
        env = dict(os.environ, LIBRARY_PATH=folder, CARGO_TARGET_DIR=str(root / "build"),
                   CARGO_PROFILE_TEST_DEBUG="0", CARGO_PROFILE_DEV_DEBUG="0")
        rows = artifacts("test", "--manifest-path", "sql_session/Cargo.toml", "--features",
                         "postgres-libpq", "--no-run", "--test", "libpq_probe", "--test", "postgres_live",
                         env=env)
        binaries = {name: libtest(rows, name) for name in ("libpq_probe", "postgres_live")}
        with tarfile.open(fileobj=destination, mode="w|", format=tarfile.USTAR_FORMAT) as archive:
            checksums = [f"{hashlib.sha256(sdk.read_bytes()).hexdigest()}  {LIBRARY}\n"]
            for name, path in binaries.items():
                with path.open("rb") as f:
                    checksums.append(f"{hashlib.file_digest(f, 'sha256').hexdigest()}  {name}\n")
                archive.add(path, arcname=name, recursive=False)
            body = "".join(checksums).encode("ascii")
            digest = tarfile.TarInfo("inputs.sha256")
            digest.size = len(body)
            archive.addfile(digest, io.BytesIO(body))


if __name__ == "__main__":
    os.umask(0o077)
    bundle(sys.argv[1], sys.stdout.buffer)
