#!/usr/bin/env python3
"""Build an optional local Berkeley DB SDK from the pinned source archive."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile


ROOT = Path(__file__).resolve().parents[2]
PIN = Path("libl400/berkeleydb.version")
DOWNLOADS = "https://www.oracle.com/database/technologies/related/berkeleydb-downloads.html"
FORMULA = "https://formulae.brew.sh/api/formula/berkeley-db.json"
ARCHIVE_SHA256 = "0cecb2ef0c67b166de93732769abdeba0555086d51de1090df325e18ee8da9c8"


def version():
    value = (ROOT / PIN).read_text().strip()
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", value):
        raise ValueError("Invalid Berkeley DB version")
    return value


def source(release):
    return f"https://download.oracle.com/berkeley-db/db-{release}.tar.gz"


def audit(fetch):
    # Oracle lists the native release separately from Java Edition and XML.
    # Cross-check the public tarball with the package manager, not the
    # different ZIP checksum on the vendor's product page.
    result = dict(source=DOWNLOADS, metadata=FORMULA, current=False)
    try:
        pin = version()
        result.update(pin=pin, archive=source(pin), sha256=ARCHIVE_SHA256)
        page = fetch(DOWNLOADS).decode()
        versions = re.findall(
            r'https?://download\.oracle\.com/otndocs/products/berkeleydb/html/'
            r'changelog_([0-9]+_[0-9]+_[0-9]+)\.html', page)
        latest = max(versions, key=lambda value: tuple(map(int, value.split("_")))).replace("_", ".")
        formula = json.loads(fetch(FORMULA))
        archive = formula["urls"]["stable"]
        result.update(latest_stable=latest, formula_version=formula["versions"]["stable"],
                      formula_sha256=archive["checksum"], formula_source=archive["url"])
        result["current"] = (pin == latest == result["formula_version"]
                             and result["formula_sha256"] == ARCHIVE_SHA256
                             and result["formula_source"] == source(pin))
    except (OSError, ValueError, KeyError, TypeError) as error:
        result["error"] = str(error)
    return result


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def prepare(archive, destination, jobs):
    release = version()
    if not 1 <= jobs <= 64:
        raise ValueError("Expected 1..64 build jobs")
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(destination)
    destination.parent.mkdir(parents=True, exist_ok=True)
    cc = Path(shutil.which(os.environ.get("CC", "cc")) or "").resolve(strict=True)
    if not cc.is_file():
        raise ValueError("Set CC to the selected C compiler")
    with tempfile.TemporaryDirectory(dir=destination.parent, prefix="bdb-") as tmp:
        work = Path(tmp)
        copy = work / "source.tar.gz"
        shutil.copyfile(archive, copy)
        if digest(copy) != ARCHIVE_SHA256:
            raise ValueError("Unexpected Berkeley DB source SHA-256")
        with tarfile.open(copy, mode="r:gz") as files:
            files.extractall(path=work, filter="data")
        tree = work / f"db-{release}"
        build = tree / "build_unix"
        staging = work / "sdk"
        library = f"libdb-{release.rsplit('.', 1)[0]}.a"
        env = dict(os.environ, CC=str(cc), CFLAGS="-O2 -g0 -std=gnu17 -fPIC")
        subprocess.run(["../dist/configure", f"--prefix={destination}", "--disable-shared",
                        "--enable-static", "--with-pic", "--disable-replication"], cwd=build, env=env, check=True)
        subprocess.run(["make", f"-j{jobs}", library], cwd=build, env=env, check=True)
        # Reject missing native dependencies before publishing the SDK.
        smoke = work / "verify.c"
        smoke.write_text("""#include <db.h>
int main(void) {
    DB *db = 0;
    int major, minor, patch;
    db_version(&major, &minor, &patch);
    if (major != DB_VERSION_MAJOR || minor != DB_VERSION_MINOR || patch != DB_VERSION_PATCH) return 1;
    if (db_create(&db, 0, 0) != 0) return 2;
    return db->close(db, 0) != 0;
}
""")
        subprocess.run([cc, "-std=gnu17", "-I", build, smoke, build / library, "-lpthread",
                        "-ldl", "-o", work / "verify"], cwd=build, env=env, check=True)
        subprocess.run([work / "verify"], cwd=build, env=env, check=True)
        (staging / "include").mkdir(parents=True)
        (staging / "lib").mkdir()
        shutil.copyfile(build / "db.h", staging / "include/db.h")
        shutil.copyfile(build / library, staging / "lib" / library)
        shutil.copyfile(tree / "LICENSE", staging / "LICENSE")
        outputs = ("include/db.h", f"lib/{library}", "LICENSE")
        (staging / "SHA256SUMS").write_text("".join(f"{digest(staging / f)}  {f}\n" for f in outputs))
        if destination.exists() or destination.is_symlink():
            raise FileExistsError(destination)
        staging.rename(destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", required=True, type=Path, help=source(version()))
    parser.add_argument("--destination", required=True, type=Path)
    parser.add_argument("--jobs", default=1, type=int)
    args = parser.parse_args()
    os.umask(0o077)
    prepare(args.archive, args.destination.absolute(), args.jobs)
