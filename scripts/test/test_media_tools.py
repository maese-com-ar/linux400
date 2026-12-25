"""Offline source, firmware, host and guest-provenance contracts."""
from copy import deepcopy
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

import candidate_review
from test_ci_iso_install import platform_inputs

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "build"))
import media_tools as tools


def releases():
    contents = {}
    for name, version in tools.VERSIONS.items():
        url = tools.upstream(name)
        if name in tools.RELEASES:
            tag = "edk2-stable" + version.replace(".", "") if name == "ovmf" else version
            contents[url] = json.dumps(dict(prerelease=False, draft=False, tag_name=tag)).encode()
        else:
            if name == "util-linux":
                series = version.rsplit(".", 1)[0]
                contents[url] = f'<a href="v{series}/">stable</a>'.encode()
                url += f'v{series}/'
            contents[url] = (f'<a href="/{name}-{version}.tar.xz">'
                             f'<a href="{name}-55.0-rc1.tar.gz">').encode()
    return contents


def fixture():
    return dict(commands={
        binary: dict(sha256="d"*64, banner=f"{binary} version {tools.VERSIONS[project]}")
        for binary, project in tools.COMMANDS.items()
    }, firmware_sha256=tools.FIRMWARE.copy())


class MediaTools(unittest.TestCase):
    def test_sources_track_latest_stable_including_a_new_kernel_utilities_series(self):
        metadata = releases()
        self.assertTrue(all(row["current"] for row in tools.audit(metadata.__getitem__).values()))
        base = tools.upstream("util-linux")
        metadata[base] += b'<a href="v100.0/">'
        metadata[base+"v100.0/"] = b'<a href="util-linux-100.0.1.tar.xz">'
        metadata[tools.upstream("xorriso")] += b'<a href="xorriso-99.0.0.tar.gz">'
        metadata[tools.upstream("ovmf")] = b'{"draft":true,"prerelease":false,"tag_name":"edk2-stable202611"}'
        del metadata[tools.upstream("grub")]
        current = tools.audit(metadata.__getitem__)
        self.assertEqual({name for name, row in current.items() if not row["current"]},
                         {"grub", "xorriso", "ovmf", "util-linux"})
        self.assertEqual(current["util-linux"]["latest_stable"], "100.0.1")

    def test_transient_gateway_failure_uses_only_official_stable_redirect(self):
        metadata = releases()
        for name, repo in tools.RELEASES.items():
            def fetch(url):
                if url == tools.upstream(name):
                    raise HTTPError(url, code, "error", {}, None)
                return metadata[url]

            base = f"https://github.com/{repo}/releases"
            tag = json.loads(metadata[tools.upstream(name)])["tag_name"]
            url = f"{base}/tag/{tag}"
            for code in (502, 503, 504):
                redirect = Mock(return_value=url)
                item = tools.audit(fetch, redirect)[name]
                self.assertTrue(item["current"])
                self.assertEqual((item["fallback"], item["api_status"], item["release"]),
                                 (base + "/latest", code, url))
                redirect.assert_called_once_with(repo)
            for invalid in (url.replace(repo, "other/repo"), url.replace("https", "http"),
                            url + "?query", url + "/extra", url + "-rc1", url + "#fragment"):
                self.assertFalse(tools.audit(fetch, Mock(return_value=invalid))[name]["current"])
            future = "edk2-stable209901" if name == "ovmf" else "99.0.0"
            item = tools.audit(fetch, Mock(return_value=f"{base}/tag/{future}"))[name]
            self.assertFalse(item["current"])
            self.assertIn("latest_stable", item)
            for code in (401, 403, 404, 429):
                redirect = Mock(return_value=url)
                self.assertFalse(tools.audit(fetch, redirect)[name]["current"])
                redirect.assert_not_called()

    def test_invalid_release_metadata_never_falls_back(self):
        metadata = releases()
        redirect = Mock()
        for payload in (b"{", b'{"draft":true,"prerelease":false}',
                        b'{"prerelease":true}', b'{"draft":false,"prerelease":false,"tag_name":"edk2-stable209913"}'):
            metadata[tools.upstream("ovmf")] = payload
            self.assertFalse(tools.audit(metadata.__getitem__, redirect)["ovmf"]["current"])
            redirect.assert_not_called()

    def test_private_build_rejects_unverified_inputs_before_extraction(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder).resolve()
            destination = base / "private"
            for name in tools.SOURCE_HASHES:
                (base / tools.source(name).rsplit("/", 1)[-1]).write_bytes(b"bad")
            with patch.object(tools.subprocess, "run") as run, self.assertRaisesRegex(ValueError, "SHA-256"):
                tools.install(destination, base)
            run.assert_not_called()
            self.assertFalse(destination.exists())
            for unsafe in (Path("relative"), base, base / "a space", base / ".." / "elsewhere"):
                with self.assertRaises(ValueError):
                    tools.install(unsafe, base)

    def test_sha256_and_version_are_bound_to_emulator_and_firmware(self):
        tools_used = fixture()
        qemu = tools_used["commands"]["qemu-system-x86_64"]
        expected = dict(firmware_sha256=tools_used["firmware_sha256"].copy(), emulator_sha256=qemu["sha256"])
        report = dict(qemu_version=qemu["banner"], platform_inputs=expected)
        candidate_review.verify_platform(tools_used, report)
        for change in ["release", "emulator", *tools.FIRMWARE]:
            changed = deepcopy(report)
            if change == "release":
                changed["qemu_version"] += "-old"
            elif change == "emulator":
                changed["platform_inputs"]["emulator_sha256"] = "b"*64
            else:
                changed["platform_inputs"]["firmware_sha256"][change] = "c"*64
            with self.assertRaises(ValueError):
                candidate_review.verify_platform(tools_used, changed)

    def test_capture_hashes_the_original_variable_template(self):
        with tempfile.TemporaryDirectory() as folder:
            code, template, emulator = [Path(folder, name) for name in (*tools.FIRMWARE, "qemu")]
            for path in (code, template, emulator):
                path.write_text(path.name)
            with patch("test_ci_iso_install.shutil.which", return_value=str(emulator)):
                first = platform_inputs(code, template)
                template.write_bytes(b"different")
                second = platform_inputs(code, template)
            self.assertNotEqual(first["firmware_sha256"], second["firmware_sha256"])
            self.assertEqual(first["emulator_sha256"], tools.digest(emulator))

    def test_release_candidates_and_embedded_version_numbers_do_not_pass(self):
        for project, pin in tools.VERSIONS.items():
            self.assertTrue(tools.matches_release(project, f"example {pin} (2026)"))
            for bad in (f"{pin}-rc1", f"{pin}~dev", f"{pin}.1", f"{pin}-alpha", f"1.0 (requires {pin} )"):
                self.assertFalse(tools.matches_release(project, f"example {bad}"), bad)
        self.assertTrue(tools.matches_release("grub", "grub-mkrescue (GRUB) 2.14-2ubuntu3"))

    def test_pending_versions_are_separate_from_invalid_evidence(self):
        data = fixture()
        self.assertEqual(tools.review(data), [])
        data["commands"]["mcopy"]["banner"] += "0"
        data["firmware_sha256"]["OVMF_CODE_4M.fd"] = "a"*64
        self.assertEqual(tools.review(data), ["mtools", "ovmf"])
        data["commands"]["findmnt"]["sha256"] = "unknown"
        with self.assertRaises(ValueError):
            tools.review(data)
        del data["commands"]["findmnt"]
        with self.assertRaises(ValueError):
            tools.review(data)
