"""Offline receipts for release components. All APK and Cargo records here are synthetic."""
import copy
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "build"))
import media_inventory as inventory

COMMIT = "a" * 40
ISO = "c" * 64
PIN = "d" * 64
PROFILE = "full"
VERSION = "0.2.0"
LOCAL = ("l400", "clc", "os400-tui", "l400-rpg-frontend")


def write(base, relative, value):
    path = base / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(value)
    return path


def packages(*names):
    return "\n\n".join(
        f"P:{name}\nV:7.3.11-r0\nA:x86_64\no:{name}\nc:{COMMIT}\nL:MIT\n"
        "m:maintainer@example.invalid\nF:etc\nL:unrelated" for name in names)


def fixture(root, profile):
    full = profile == "full"
    write(root, "alpine-builder.txt", "alpine:3.25.1@sha256:" + PIN)
    write(root, "alpine-indexes.sha256", "".join(
        f"{PIN}  {repo}/x86_64/APKINDEX.tar.gz\n" for repo in ("main", "community")))
    write(root, "kernel-version", "7.3.11-0-" + ("lts" if full else "virt"))
    write(root, "alpine-builder.packages", packages("tar", "python3", "bash", "coreutils"))
    kernel = ("linux-lts", "zfs-lts") if full else ("linux-virt",)
    write(root, "kernel/lib/apk/db/installed", packages("busybox-static", *kernel))
    write(root, "rootfs-build/lib/apk/db/installed", packages("postgresql19", "gcc", "gnucobol"))
    product = root / "rootfs-build/opt/l400"
    write(product, "profile", f"artifact_profile={profile}\n")
    write(product, "base-version", VERSION)
    compiler = dict(host="x86_64-unknown-linux-musl", verbose="rustc 1.101.0 (4fe83d837 2026-12-22)\n", sha256=PIN)
    write(product, "rpg/manifest.json", json.dumps(dict(rustc=compiler, source_commit=COMMIT)))
    write(product, "rust/sdk.json", json.dumps(dict(rustc=compiler)))
    cargo = dict(scope=inventory.CARGO_SCOPE, lock_sha256=PIN,
                 packages=[dict(name=name, version=VERSION, source=name + "/Cargo.toml", sha256=PIN,
                                license=None if name == "l400" else "MIT") for name in LOCAL])
    tools = inventory.media_tools
    binaries = {b: dict(banner=f"{b} {tools.VERSIONS[p]}", sha256=PIN) for b, p in tools.COMMANDS.items()}
    inputs = dict(commands=binaries, firmware_sha256=tools.FIRMWARE.copy())
    with patch.object(inventory, "cargo_packages", return_value=cargo), \
            patch.object(inventory.recovery_tools, "check", return_value={
                k: inventory.recovery_tools.PINS[k] for k in ("compiler", "modules", "binaries")}), \
            patch.object(tools, "capture", return_value=inputs):
        return inventory.generate(root, profile, VERSION, COMMIT, ISO)


class Components(unittest.TestCase):
    def test_both_kernel_flavors_and_missing_license_report(self):
        with TemporaryDirectory() as directory:
            for profile in ("full", "degraded"):
                data = fixture(Path(directory), profile)
                report = inventory.review(data, profile, VERSION, COMMIT, ISO)
                self.assertEqual(report["licenses_to_review"], ["cargo/l400@0.2.0"])
                self.assertEqual(report["counts"]["kernel_inputs"], 3 if profile == "full" else 2)
                for forbidden in ("maintainer@", "unrelated", directory):
                    self.assertNotIn(forbidden, json.dumps(data))

    def test_older_receipt_cannot_claim_current_tools(self):
        with TemporaryDirectory() as directory:
            data = fixture(Path(directory), PROFILE)
            self.assertEqual(inventory.review(data, PROFILE, VERSION, COMMIT, ISO)["tools_to_review"], [])
            del data["host_tools"]
            with self.assertRaises(KeyError):
                inventory.review(data, PROFILE, VERSION, COMMIT, ISO)
            data["schema"] = inventory.LEGACY_SCHEMA
            result = inventory.review(data, PROFILE, VERSION, COMMIT, ISO)
            self.assertEqual(result["tools_to_review"], ["unrecorded"])

    def test_new_schema_requires_reviewed_recovery_tools(self):
        with TemporaryDirectory() as directory:
            data = fixture(Path(directory), PROFILE)
            data["recovery"]["compiler"] = "go1.27.4"
            with self.assertRaises(ValueError):
                inventory.review(data, PROFILE, VERSION, COMMIT, ISO)
            del data["recovery"]
            with self.assertRaises(ValueError):
                inventory.review(data, PROFILE, VERSION, COMMIT, ISO)
            data["schema"] = inventory.HOST_SCHEMA
            self.assertEqual(inventory.review(data, PROFILE, VERSION, COMMIT, ISO)["tools_to_review"], [])

    def test_each_input_is_required_and_scoped_to_one_medium(self):
        with TemporaryDirectory() as directory:
            original = fixture(Path(directory), PROFILE)
            for keys, value in [
                    (("profile",), "degraded"), (("version",), "0.3.0"), (("source_commit",), "b"*40),
                    (("iso_sha256",), "b"*64), (("rustc", "host"), "aarch64-unknown-linux-musl"),
                    (("cargo", "lock_sha256"), "bad"), (("alpine", "indexes_sha256"), {"main": PIN}),
                    (("alpine", "packages", "builder"), []), (("alpine", "kernel"), "7.3.11-0-virt"),
                    (("alpine", "packages", "kernel_inputs", 0, "source_commit"), "bad"),
                    (("cargo", "packages", 0, "license"), 2), (("cargo", "packages", 0, "source"), "../Cargo.toml"),
                    (("cargo", "packages", 0, "sha256"), "a"), (("cargo", "packages"), [*original["cargo"]["packages"]]*2)]:
                with self.subTest(keys=keys), self.assertRaises(ValueError):
                    data = copy.deepcopy(original)
                    item = data
                    for key in keys[:-1]:
                        item = item[key]
                    item[keys[-1]] = value
                    inventory.review(data, PROFILE, VERSION, COMMIT, ISO)

    def test_sdk_and_native_package_must_identify_same_compiler_and_source(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            fixture(root, PROFILE)
            with self.assertRaisesRegex(ValueError, "another source"):
                inventory.generate(root, PROFILE, VERSION, "b"*40, ISO)
            write(root, "rootfs-build/opt/l400/rust/sdk.json", '{"rustc": {}}')
            with self.assertRaisesRegex(ValueError, "Installed Rust SDK"):
                inventory.generate(root, PROFILE, VERSION, COMMIT, ISO)

    def test_do_not_conflate_duplicate_or_foreign_apk_records(self):
        with TemporaryDirectory() as directory:
            for corrupt in (packages("gcc", "gcc"), packages("gcc").replace("x86_64", "aarch64"),
                            packages("gcc").replace("L:MIT", "L:MIT\nL:Apache-2.0")):
                with self.assertRaises(ValueError):
                    inventory.apk_packages(write(Path(directory), "installed", corrupt))

    def test_locked_crates_use_registry_checksums_and_portable_local_manifests(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            manifest = write(root, "libl400/Cargo.toml", "[package]")
            library = dict(name="l400", version=VERSION)
            other = dict(name="dep", version="1", source=inventory.REGISTRY)
            metadata = dict(packages=[dict(library, source=None, manifest_path=str(manifest)),
                                      dict(other, license="MIT")])
            lock = dict(package=[library, dict(other, checksum=PIN)])
            rows = inventory.locked_packages(lock, metadata, root)
            self.assertEqual((rows[0]["source"], rows[0]["sha256"]), ("crates.io", PIN))
            self.assertEqual((rows[1]["source"], rows[1]["sha256"]), ("libl400/Cargo.toml", inventory.digest(manifest)))
            for bad in ([library], [library, dict(other, checksum="")], [library, library], [other | {"version": "2"}]):
                with self.assertRaises(ValueError):
                    inventory.locked_packages(dict(package=bad), metadata, root)
            with self.assertRaises(ValueError):
                inventory.locked_packages(lock, metadata, root / "elsewhere")
