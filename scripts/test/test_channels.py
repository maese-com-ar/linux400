"""Contracts for branch and tag admission. All remote services are synthetic."""
from pathlib import Path
import hashlib
import json
import os
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/ci"))
import channel_job as job
import channels as ch
import serve_channel as station
import release_version


class Channels(unittest.TestCase):
    def test_tag_grammar(self):
        for label, branch in [("v1.2.3-alfa.2", "develop"), ("v1.2.3-beta.4", "testing"),
                              ("v1.2.3", "main"), ("v1.2.3-ga", "main")]:
            self.assertEqual(ch.parse_tag(label).branch, branch)
        self.assertEqual(ch.parse_tag("v1.2.3").canonical, "v1.2.3-ga")
        for invalid in ("1.2.3", "v1.2.3-alpha.2", "v1.2.3-rc.1", "v01.2.3", "v1.2.3-beta.0",
                        "v1.2.3-beta.01", "v1.2.3-ga.1", "v1.2.3\n", "v1.2.*", "v1.2.3/other"):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                ch.parse_tag(invalid)

    def test_monotonic_serials_per_channel_and_ga_alias_collision(self):
        old = job.coordinates(["ptf-123", "v1.2.3-alfa.9", "v1.2.3-beta.3", "v1.2.2-ga", "v1.2.1"])
        label = "1.2.3-alfa.3"
        self.assertEqual(job.next_release("develop", "1.2.3", label, []).tag, "v1.2.3-alfa.3")
        for branch, expected in [("develop", "v1.2.3-alfa.10"), ("testing", "v1.2.3-beta.4"),
                                 ("main", "v1.2.3")]:
            new = job.next_release(branch, "1.2.3", label, old)
            self.assertEqual(new.tag, expected)
            self.assertEqual([x.branch for x in ch.retention(new, old)], [] if branch == "main" else [branch])
        with self.assertRaises(ValueError):
            ch.retention(ch.parse_tag("v1.2.2"), old)
        with self.assertRaises(ValueError):
            ch.retention(ch.parse_tag("v1.2.3-beta.1"), old)

    def test_packagers_use_the_same_tag_and_maintenance_level(self):
        base = release_version.versions(ROOT)[0]
        for suffix in ("-alfa.73", "-beta.2", "-ga", ""):
            with patch.dict(os.environ, WAIMANU_RELEASE_TAG="v" + base + suffix):
                self.assertEqual(release_version.versions(ROOT), (base, base + suffix.removesuffix("-ga")))
        with patch.dict(os.environ, WAIMANU_RELEASE_TAG="v0.0.0-beta.1"), self.assertRaises(ValueError):
            release_version.versions(ROOT)

    def test_forks_comments_retries_and_different_workflows_cannot_allocate_workers(self):
        sha = "a" * 40
        run = dict(event="push", path=job.FLOW, head_sha=sha, repository=dict(id=ch.REPO_ID),
                   head_repository=dict(id=ch.REPO_ID), actor=dict(id=ch.OWNER_ID),
                   triggering_actor=dict(id=ch.OWNER_ID), head_branch="develop")
        self.assertTrue(station.approved_run(run, sha, "develop"))
        for k, v in [("event", "pull_request"), ("event", "pull_request_target"), ("head_sha", "b"*40),
                     ("head_repository", dict(id=17)), ("actor", dict(id=4)), ("triggering_actor", dict(id=1)),
                     ("path", "other.yml"), ("head_branch", "main")]:
            self.assertFalse(station.approved_run({**run, k: v}, sha, "develop"))

    def test_expected_merge_parents_required(self):
        sha = "b" * 40
        pr = dict(number=7, merged_at="date", merge_commit_sha=sha, base=dict(ref="testing"),
                  head=dict(ref="develop", sha="a"*40, repo=dict(full_name=ch.REPO)))
        data = [dict(object=dict(type="commit", sha=sha)),
                dict(parents=[{}, {"sha": "a"*40}], commit=dict(verification=dict(verified=True))),
                [pr], dict(merged=True, merged_by=dict(id=ch.OWNER_ID))]
        with patch.object(job, "api", side_effect=data):
            job.verify_merge("testing", sha)
        pr["head"]["ref"] = "other"
        with patch.object(job, "api", side_effect=data), self.assertRaises(ValueError):
            job.verify_merge("testing", sha)

    def test_signed_tag_pins_every_byte(self):
        release = ch.parse_tag("v1.2.3-beta.2")
        sha, pin = "c"*40, "a"*64
        tag = dict(tag=release.tag, verification=dict(verified=True), object=dict(type="commit", sha=sha),
                   message=f"Waimanu {release.tag}\n\nArtifacts-SHA256: {pin}\n")
        replies = [dict(object=dict(type="tag", sha="d"*40)), tag]
        with patch.object(job, "api", side_effect=replies):
            job.signed_tag(release, sha, pin)
        for k, v in [("verification", dict(verified=False)), ("message", "no digest"),
                     ("object", dict(type="commit", sha="e"*40)), ("tag", "v1.2.3")]:
            with patch.object(job, "api", side_effect=[replies[0], {**tag, k: v}]), self.assertRaises(ValueError):
                job.signed_tag(release, sha, pin)

    def test_asset_integrity(self):
        with tempfile.TemporaryDirectory() as t:
            package = Path(t)
            assets = package / "assets"
            assets.mkdir()
            release = ch.parse_tag("v1.2.3")
            sha = "d"*40
            names = ["GUIDE.md", "compose.yaml", "l400-ptf-server", "l400-ptf-create",
                     *["linux400-1.2.3-" + suffix for suffix in
                       ("full-x86_64.iso", "degraded-x86_64.iso", "notices.zip", "sources.zip")]]
            for name in names:
                (assets / name).write_text(name)
            for file in (package / "library.tar", package / "image.tar", assets / "site.tar"):
                file.write_text(file.name)
            hashes = {n: hashlib.sha256(n.encode()).hexdigest() for n in names}
            sums = assets / "SHA256SUMS"
            sums.write_text("".join(f"{h}  {n}\n" for n, h in hashes.items()))
            hashes[sums.name] = job.file_hash(sums)
            manifest = dict(source_commit=sha, version=release.version, release_tag=release.tag, assets_sha256=hashes,
                            docker=dict(repository=ch.IMAGE, scout=dict(age_cves=0), digest="sha256:"+"e"*64))
            (assets / "manifest.json").write_text(json.dumps(manifest))
            self.assertEqual(job.inspect_package(package, release, sha)["source"], sha)
            (assets / "GUIDE.md").write_text("changed")
            with self.assertRaises(ValueError):
                job.inspect_package(package, release, sha)


if __name__ == "__main__":
    unittest.main()
