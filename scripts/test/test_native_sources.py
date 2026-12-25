"""Check the SDK and image audit with finite provider fixtures, without Docker."""

from copy import deepcopy
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from test_dependency_version_audit import AUDIT

native = AUDIT.native_sources


def metadata(pins):
    result = {}
    for name, (repo, prefix) in native.RELEASES.items():
        version = pins[name]["version"]
        tag = prefix + version
        assets = []
        for arch, target in native.ARCHES.items():
            filename = (f"LLVM-{version}-Linux-{target}.tar.zst" if name == "llvm" else
                        f"bpf-linker-{arch}-unknown-linux-musl.tar.zst")
            url = f"https://github.com/{repo}/releases/download/{tag}/{filename}"
            assets.append(dict(name=filename, state="uploaded", browser_download_url=url,
                               digest="sha256:" + pins[name]["archives"][arch]))
        result[f"https://api.github.com/repos/{repo}/releases/latest"] = dict(
            assets=assets, draft=False, prerelease=False, tag_name=tag)
    result[native.BPF_CRATE] = dict(crate=dict(max_stable_version=pins["bpf-linker"]["version"]))
    result[native.POSTGRES] = [dict(current=False, supported=True, major="98", latestMinor="9"),
                               dict(current=True, supported=True, major="99", latestMinor="4")]
    result[native.UBUNTU] = ("Version: 99.99\nSupported: 0\n\nVersion: 22.04.2 LTS\nSupported: 1\n\n"
                            f"Version: {pins['ubuntu']['version']}\nSupported: 1").encode()
    for name, tag in (("postgres", "99.4"), ("postgres-alpine", "99.4-alpine"),
                      ("ubuntu", pins["ubuntu"]["version"])):
        image = name.split("-")[0]
        result[f"https://hub.docker.com/v2/repositories/library/{image}/tags/{tag}"] = dict(
            name=tag, tag_status="active", digest="sha256:" + pins[name]["sha256"],
            images=[dict(os="linux", architecture=arch) for arch in ("arm64", "amd64")])
    return result


class NativeSources(unittest.TestCase):
    def setUp(self):
        from contextlib import chdir
        self.enterContext(chdir(Path(__file__).resolve().parents[2]))
        self.pins = native.pins()
        self.fixture = metadata(self.pins)

    def audit(self, fixture):
        def fetch(url):
            data = fixture[url]
            return data if isinstance(data, bytes) else json.dumps(data).encode()
        return native.audit(fetch)

    def test_cross_check_published_assets_images_and_build_files(self):
        report = self.audit(self.fixture)
        self.assertTrue(native.verified(report))
        self.assertEqual(report["postgres"]["latest_stable"], "99.4")
        self.assertEqual(report["postgres-alpine"]["latest_stable"], "99.4")
        for args in (dict(media=True), dict(native=True)):
            inputs = AUDIT.inputs([], False, **args)
            self.assertLessEqual(set(map(str, native.INPUTS)), inputs.keys())
        self.assertNotIn(str(native.SDK), AUDIT.inputs([], False))

    def test_changed_or_incomplete_offline_evidence(self):
        actual = self.audit(self.fixture)
        for name in actual:
            for changes in (dict(latest={}), dict(pin={}), dict(current=False),
                            dict(source="test"), dict(error="missing"), dict(latest_stable="0.0.1")):
                report = deepcopy(actual)
                report[name].update(changes)
                with self.subTest(name=name, changes=changes):
                    self.assertFalse(native.verified(report))
        del actual["postgres-alpine"]
        self.assertFalse(native.verified(actual))

    def test_reject_unpublished_ambiguous_or_modified_release(self):
        for name in native.RELEASES:
            url = self.audit(self.fixture)[name]["source"]
            asset = self.fixture[url]["assets"][1]
            for changes in (dict(draft=True), dict(prerelease=True), dict(tag_name="latest"), dict(assets=[]),
                            dict(assets=self.fixture[url]["assets"] + [asset])):
                data = deepcopy(self.fixture)
                data[url].update(changes)
                self.assertFalse(self.audit(data)[name]["current"])
            for changes in (dict(digest="sha256:" + "0"*64), dict(state="open"),
                            dict(browser_download_url="https://example.invalid/")):
                data = deepcopy(self.fixture)
                data[url]["assets"][1].update(changes)
                self.assertFalse(self.audit(data)[name]["current"])
        self.fixture[native.BPF_CRATE]["crate"]["max_stable_version"] = "9.0.0"
        self.assertFalse(self.audit(self.fixture)["bpf-linker"]["current"])

    def test_reject_wrong_tag_digest_arch_or_missing_registry(self):
        report = self.audit(self.fixture)
        for name in ("ubuntu", "postgres-alpine", "postgres"):
            for changes in (dict(name="wrong"), dict(digest="sha256:" + "0"*64),
                            dict(tag_status="inactive"), dict(images=[dict(os="linux", architecture="amd64")])):
                data = deepcopy(self.fixture)
                data[report[name]["source"]].update(changes)
                self.assertFalse(self.audit(data)[name]["current"])
        self.fixture[native.POSTGRES].append(self.fixture[native.POSTGRES][-1])
        self.assertFalse(self.audit(self.fixture)["postgres"]["current"])
        for item in native.audit(lambda url: b"unavailable").values():
            self.assertFalse(item["current"])
            self.assertIn("error", item)

    def test_docker_and_test_inputs_must_agree(self):
        with TemporaryDirectory() as temp:
            original = native.DOCKER.read_text()
            image = self.pins["ubuntu"]["sha256"]
            docker = Path(temp, "Dockerfile")
            for modified in (original.replace(image, "0"*64), original.replace("--default-toolchain ", ""),
                             original + original):
                docker.write_text(modified)
                with patch.object(native, "DOCKER", docker), self.assertRaises(ValueError):
                    native.pins()
