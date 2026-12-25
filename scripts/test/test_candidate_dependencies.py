"""Offline dependency evidence fixtures. No registry, installation or key is needed."""

from contextlib import chdir
from copy import deepcopy
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import tomllib
import unittest
from unittest.mock import patch

import candidate_dependencies as dep

LOCK = "Cargo.lock"
ROOT_MANIFEST = '[workspace]\nmembers = ["parent"]\n'
LOCAL = "parent/Cargo.toml"
MANIFEST = '[package]\nname="parent"\nversion="2.0.0"\nlicense="MIT"\n[dependencies]\nchild="1.0.0"\n'
CHECKSUM = "a"*64
CARGO = f"""version = 4
[[package]]
name = "parent"
version = "2.0.0"
dependencies = ["child 1.0.0"]

[[package]]
name = "child"
version = "1.0.0"
source = "{dep.audit.locked_registry.INDEX}"
checksum = "{CHECKSUM}"
"""
LOCKS = {LOCK: tomllib.loads(CARGO)["package"]}


def sample():
    inputs = {LOCK: sha256(CARGO.encode()).hexdigest(), LOCAL: sha256(MANIFEST.encode()).hexdigest(),
              "Cargo.toml": sha256(ROOT_MANIFEST.encode()).hexdigest()}
    item = dict(crate="child", version="1.0.0", locks=[LOCK], checksum=CHECKSUM,
                source=dep.audit.locked_registry.source("child"), current=True, latest_stable="1.0.0")
    return dict(started_at="2025-01-01T11:00:00+00:00", finished_at="2025-01-01T11:01:00+00:00",
                lock_checks={LOCK: dict(current=True, changes=[], constrained=[])},
                inputs_sha256=inputs, registry_versions=[item], requires_adaptation=[], unresolved=[],
                all_registry_versions_current=True, rust=dict(installed="rustc 1.0.0", pin="1.0.0"),
                alpine=dict(main=dict(sha256="b"*64), community=dict(sha256="c"*64),
                            builder=dict(expected="alpine:test")),
                crates=[dict(crate="child", source="https://crates.io/api/v1/crates/child",
                             declared=[dict(manifest=LOCAL, version="1.0.0")], resolved={LOCK: ["1.0.0"]},
                             latest_stable="1.0.0", declarations_current=True)])


def components(profile, candidate):
    return dict(iso_sha256=candidate["media_sha256"][profile], version="test",
                source_commit=candidate["source_commit"], profile=profile, rustc=dict(version="rustc 1.0.0"),
                cargo=dict(lock_sha256=sample()["inputs_sha256"][LOCK], packages=[
                    dict(name="child", version="1.0.0", sha256=CHECKSUM, source="crates.io"),
                    dict(name="parent", version="2.0.0", sha256=sample()["inputs_sha256"][LOCAL],
                         license="MIT", source=LOCAL)]),
                alpine=dict(image="alpine:test", indexes_sha256={"main": "b"*64, "community": "c"*64}))


def write(path, value):
    raw = value if isinstance(value, bytes) else json.dumps(value).encode()
    path.write_bytes(raw)
    return sha256(raw).hexdigest()


class Report(unittest.TestCase):
    def test_snapshot_binds_regular_file_time_and_external_digest(self):
        with TemporaryDirectory() as temp:
            path = Path(temp, "audit.json")
            pin = write(path, sample())
            self.assertEqual(dep.snapshot(path, pin), sample())
            link = Path(temp, "link")
            link.symlink_to(path)
            with self.assertRaises(ValueError):
                dep.snapshot(link, pin)
            path.write_bytes(path.read_bytes()+b" ")
            with self.assertRaises(ValueError):
                dep.snapshot(path, pin)
            for content in (b'{"a":0,"a":0}', b"[]", b"x"*(4*1024**2+1),
                            dict(sample(), finished_at="2024-01-01T11:00:00+00:00"),
                            dict(sample(), finished_at="2999-01-01T11:00:00+00:00"),
                            dict(sample(), finished_at="2025-01-01T11:00:00")):
                with self.assertRaises(ValueError):
                    dep.snapshot(path, write(path, content))

    def test_registry_binds_membership_checksum_latest_and_lock_resolution(self):
        self.assertEqual(dep.lock_evidence(sample(), LOCKS), [])
        for changes in (dict(locks=[]), dict(version="1.0.1"), dict(crate="other"), dict(error="unknown"),
                        dict(current=False), dict(latest_stable="0.9.0", current=False), dict(source="private"),
                        dict(checksum="b"*64), dict(constraints={})):
            report = sample()
            report["registry_versions"][0].update(changes)
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                dep.lock_evidence(report, LOCKS)
        for changes in (dict(lock_checks={}), dict(unresolved=["network"]), dict(registry_versions=[]),
                        dict(all_registry_versions_current=False), dict(requires_adaptation=["other"])):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                dep.lock_evidence(dict(sample(), **changes), LOCKS)
        report = sample()
        report["lock_checks"][LOCK]["changes"].append("new")
        with self.assertRaises(ValueError):
            dep.lock_evidence(report, LOCKS)

    def test_constraint_requires_an_actual_edge_and_cannot_count_as_upgraded(self):
        report = sample()
        limit = dict(parent="parent", version="2.0.0", requirement="^1.0.0")
        report["registry_versions"][0].update(latest_stable="2.0.0", current=False, constraints={LOCK: limit})
        with self.assertRaises(ValueError):
            dep.lock_evidence(report, LOCKS)
        report.update(all_registry_versions_current=False, requires_adaptation=["child@1.0.0"])
        for unresolved in ([], ["upgrade/child@1.0.0"]):
            report["unresolved"] = unresolved
            self.assertEqual(dep.lock_evidence(report, LOCKS), ["child@1.0.0"])
        for changes in (dict(parent="absent"), dict(version="0.0.1"), dict(requirement=" ")):
            invalid = deepcopy(report)
            invalid["registry_versions"][0]["constraints"][LOCK].update(changes)
            with self.assertRaises(ValueError):
                dep.lock_evidence(invalid, LOCKS)
        wrong = deepcopy(LOCKS)
        wrong[LOCK][0]["dependencies"] = ["child 1.1.0"]
        with self.assertRaises(ValueError):
            dep.lock_evidence(report, wrong)
        report["registry_versions"][0]["constraints"].clear()
        with self.assertRaises(ValueError):
            dep.lock_evidence(report, LOCKS)

    def test_media_packages_and_indexes_are_exact(self):
        with TemporaryDirectory() as temp, chdir(temp):
            Path("parent").mkdir()
            Path(LOCAL).write_text(MANIFEST)
            media = components("full", dict(source_commit="a"*40, media_sha256={"full": "1"*64}))
            dep.check_media(media, sample(), LOCKS[LOCK])
            for section, field, change in (("cargo", "lock_sha256", "c"*64), ("rustc", "version", "rustc 0"),
                                           ("alpine", "image", "alpine:other"), ("alpine", "indexes_sha256", {})):
                bad = deepcopy(media)
                bad[section][field] = change
                with self.assertRaises(ValueError):
                    dep.check_media(bad, sample(), LOCKS[LOCK])
            for n, field, change in ((0, "sha256", "d"*64), (1, "license", "other"), (1, "name", "unknown")):
                bad = deepcopy(media)
                bad["cargo"]["packages"][n][field] = change
                with self.assertRaises(ValueError):
                    dep.check_media(bad, sample(), LOCKS[LOCK])
            media["cargo"]["packages"][1] = media["cargo"]["packages"][0]
            with self.assertRaises(ValueError):
                dep.check_media(media, sample(), LOCKS[LOCK])

    def test_offline_pair_matches_commit_and_rejects_partial_or_changed_checkout(self):
        with TemporaryDirectory() as temp, chdir(temp), patch.dict(os.environ, clear=True,
                PATH=os.environ["PATH"], HOME=temp, GIT_CONFIG_NOSYSTEM="1"):
            root = Path.cwd()
            Path("parent").mkdir()
            Path("Cargo.toml").write_text(ROOT_MANIFEST)
            Path(LOCK).write_text(CARGO)
            Path(LOCAL).write_text(MANIFEST)
            subprocess.run(["git", "init", "-q", "--template=", "--object-format=sha1"], check=True)
            subprocess.run(["git", "add", "--", LOCAL, LOCK, "Cargo.toml"], check=True)
            subprocess.run(["git", "-c", "user.name=fixture", "-c", "user.email=fixture@example.invalid",
                            "commit", "-qm", "temporary inputs"], check=True)
            commit = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
            candidate = dict(version="test", source_commit=commit, media_sha256={"full": "1"*64, "degraded": "2"*64})
            media = {p: components(p, candidate) for p in dep.PROFILES}
            path = root / "versions.json"
            pin = write(path, sample())
            with patch.object(dep, "ROOT", root), patch.object(dep, "check_tools") as tools:
                result = dep.review(path, pin, candidate, media)
                tools.assert_called_once_with(sample())
                self.assertEqual(result["requires_adaptation"], [])
                self.assertEqual((result["inputs"], result["direct"], result["registry"]), (3, 1, 1))
                for field in ("iso_sha256", "source_commit", "version", "profile"):
                    bad = deepcopy(media)
                    bad["degraded"][field] = "other"
                    with self.assertRaises(ValueError):
                        dep.review(path, pin, candidate, bad)
                with self.assertRaises(ValueError):
                    dep.review(path, pin, candidate, dict(media, full=None))
                contradictory = sample()
                contradictory["crates"][0]["resolved"][LOCK] = []
                with self.assertRaises(ValueError):
                    dep.review(path, write(path, contradictory), candidate, media)
                Path(LOCAL).write_text(MANIFEST + "\n")
                with self.assertRaises(ValueError):
                    dep.review(path, write(path, sample()), candidate, media)
                changed = sample()
                changed["inputs_sha256"][LOCAL] = sha256(Path(LOCAL).read_bytes()).hexdigest()
                with self.assertRaisesRegex(ValueError, "differ from the candidate"):
                    dep.review(path, write(path, changed), candidate, media)
                Path(LOCAL).unlink()
                with self.assertRaisesRegex(ValueError, "Incomplete candidate"):
                    dep.git_inputs(commit, {LOCK: ""})
                Path(LOCAL).symlink_to(root / LOCK)
                with self.assertRaises(ValueError):
                    dep.git_inputs(commit, sample()["inputs_sha256"])
