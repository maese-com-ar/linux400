"""Check the sign-on files in a staged live root or the exact ISO before installation."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import sys
import subprocess
from tempfile import TemporaryDirectory

from test_ci_iso_install import verify_digest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "build"))
from media_tools import matches_release

RUNTIME = Path(__file__).resolve().parents[1] / "runtime"
SCRIPTS = {
    "usr/local/bin/l400-console-autologin": "l400-console-autologin.sh",
    "usr/local/bin/l400-installer": "l400-installer.sh",
    "usr/local/bin/l400-session": "l400-session.sh",
    "usr/local/sbin/install-linux400": "install_linux400.sh",
    "usr/local/sbin/l400-runtime-installed": "l400-runtime-installed.sh",
    "opt/l400/scripts/runtime/l400_installed_access.py": "l400_installed_access.py",
}
ELFS = [f"opt/l400/bin/{name}" for name in ("os400-tui", "l400-runtime", "l400-session", "l400-bootstrap")]
FIELDS = ("etc/passwd", "etc/shadow", "etc/inittab", "etc/motd", "etc/profile.d/l400-env.sh",
          "home/qsecofr/.profile", "opt/l400/profile")
TUI = "usr/local/bin/os400-tui"
MARKER = "etc/l400/installed"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def inspect(root, expected=None):
    require(root.is_dir() and not root.is_symlink(), "Missing live root")
    root = root.resolve()
    for name in (*FIELDS, *ELFS, *SCRIPTS, TUI, MARKER):
        path = root / name
        require(path.parent.resolve() == path.parent, f"Unexpected link in path to {name}")
        if name == MARKER:
            require(not os.path.lexists(path), "Installed marker on live media")
        elif name == TUI:
            require(path.is_symlink() and os.readlink(path) == "/opt/l400/bin/os400-tui", "Wrong TUI link")
        else:
            mode = path.lstat().st_mode
            require(stat.S_ISREG(mode) and not mode & 0o7022, f"Expected a protected regular file at {name}")
            if name in ELFS or name in SCRIPTS and name.startswith("usr/"):
                require(mode & 0o111 == 0o111, f"Missing executable mode at {name}")
            if name in ELFS:
                with path.open("rb") as binary:
                    require(binary.read(4) == b"\x7fELF", f"Missing native executable at {name}")
            if name in SCRIPTS:
                require(mode & 0o444 == 0o444, f"Operator cannot read script at {name}")
                require(path.read_bytes() == (RUNTIME / SCRIPTS[name]).read_bytes(),
                        f"Packaged session code differs from the selected source at {name}")

    profile = (root / "opt/l400/profile").read_text().strip()
    require(profile in {"artifact_profile=" + p for p in ("dev", "degraded", "full")}, "Unexpected profile")
    profile = profile.split("=")[1]
    require(expected is None or profile == expected, "Different artifact profile")
    accounts = [row.split(":") for row in (root / "etc/passwd").read_text().splitlines()]
    require(all(len(row) == 7 and row[2].isascii() and row[2].isdecimal() for row in accounts),
            "Invalid live account table")
    privileged = [row for row in accounts if int(row[2]) == 0 or row[0] in ("root", "qsecofr")]
    require(privileged == [["qsecofr", "x", "0", "0", "Linux/400 Security Officer",
                            "/home/qsecofr", "/usr/local/bin/l400-session"]], "Unexpected privileged login")
    shadow = root / "etc/shadow"
    require(not shadow.stat().st_mode & 0o007, "Unprotected live credential file")
    entries = [line.split(b":") for line in shadow.read_bytes().splitlines()]
    admin = [row for row in entries if row[0] in (b"root", b"qsecofr")]
    require(len(admin) == 1 and len(admin[0]) == 9 and admin[0][0] == b"qsecofr" and admin[0][1],
            "Unexpected live credential accounts")
    table = (root / "etc/inittab").read_text().splitlines()
    for tty, option, term in (("tty1", "", "linux"), ("ttyS0", "-L ", "vt100")):
        entry = f"{tty}::respawn:/sbin/getty {option}-n -l /usr/local/bin/l400-console-autologin 115200 {tty} {term}"
        require([line for line in table if line.startswith(tty + ":")] == [entry], f"Wrong {tty} entry")
    require(not any("l400-runtime-installed" in line for line in table if not line.startswith("#")),
            "Installed supervisor on live media")
    require((root / "home/qsecofr/.profile").read_text().rstrip().endswith("exec /usr/local/bin/l400-session")
            and 'export L400_ROOT="/l400"' in (root / "etc/profile.d/l400-env.sh").read_text().splitlines()
            and not (root / "etc/motd").stat().st_size, "Unexpected login profile")
    return dict(profile=profile, consoles=["tty1", "ttyS0"], scripts=len(SCRIPTS), executables=len(ELFS))


def boot_menu(config, profile):
    expected = [("Waimanu Linux Live", ["l400.live=1"])]
    if profile in ("degraded", "dev"):
        expected.append(("Waimanu Linux Live PostgreSQL demo (ephemeral)", ["l400.live=1", "l400.demo=postgres"]))
    expected.extend([("Waimanu Linux Install", ["l400.install=1"]), ("Waimanu Linux Rescue", ["l400.rescue=1"])])
    require(re.findall(r"^\s*set default=(.*)$", config, re.M) == ["0"], "Unexpected GRUB default")
    entries = re.split(r"(?m)^\s*menuentry\s+", config)[1:]
    require(len(entries) == len(expected), "Boot entries differ from the packaged profile")
    for entry, (title, modes) in zip(entries, expected, strict=True):
        key = " --hotkey=d" if "l400.demo=postgres" in modes else ""
        kernels = re.findall(r"^\s*linux\s+/boot/vmlinuz (.+)$", entry, re.M)
        require(entry.splitlines()[0] == f'"{title}"{key} {{' and len(kernels) == 1
                and [word for word in kernels[0].split() if word.startswith("l400.")] == modes,
                f"Unexpected label or boot mode for {title}")


def inspect_iso(path, pin, profile):
    require(not path.is_symlink() and re.fullmatch("[0-9a-f]{64}", pin), "Expected a regular pinned ISO")
    path = path.resolve(strict=True)
    verify_digest(path, pin)
    # This release also exits 1 after printing its valid version banner.
    probe = subprocess.run(["unsquashfs", "-version"], stdout=subprocess.PIPE,
                           stderr=subprocess.STDOUT, timeout=15, text=True)
    banner = probe.stdout.splitlines()
    require(probe.returncode in (0, 1) and banner and banner[0].startswith("unsquashfs version ")
            and matches_release("squashfs-tools", banner[0]), "Unexpected unsquashfs version")
    with TemporaryDirectory(prefix="l400-console-") as tmp:
        work = Path(tmp)
        image, config, root = work / "live.sqfs", work / "grub.cfg", work / "root"
        subprocess.run(["xorriso", "-osirrox", "on", "-indev", path,
                        "-extract", "/live/rootfs.squashfs", image,
                        "-extract", "/boot/grub/grub.cfg", config],
                       check=True, capture_output=True, timeout=180)
        require(all(stat.S_ISREG(p.lstat().st_mode) for p in (image, config)), "Missing live boot files")
        # unsquashfs applies the caller's umask. Reproduce the on-media modes
        # inside the private parent, including any unexpected write permission.
        subprocess.run(["unsquashfs", "-processors", "1", "-no-progress", "-no-xattrs",
                        "-no-wildcards", "-strict-errors", "-d", root, image,
                        *FIELDS, *ELFS, *SCRIPTS, TUI, MARKER],
                       check=True, capture_output=True, timeout=180, umask=0)
        result = inspect(root, profile)
        boot_menu(config.read_text(), result["profile"])
        verify_digest(path, pin)
        return dict(result, iso_sha256=pin, squashfs_sha256=digest(image), unsquashfs=banner[0])


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--iso", type=Path)
    source.add_argument("--rootfs", type=Path)
    parser.add_argument("--iso-sha256")
    parser.add_argument("--profile", choices=("dev", "degraded", "full"))
    args = parser.parse_args()
    if bool(args.iso) != (args.iso_sha256 is not None):
        parser.error("--iso and --iso-sha256 are required together")
    try:
        result = (inspect_iso(args.iso, args.iso_sha256, args.profile) if args.iso
                  else inspect(args.rootfs, args.profile))
    except (ValueError, OSError, RuntimeError, subprocess.SubprocessError) as error:
        parser.error(f"Console packaging check failed. {error}")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
