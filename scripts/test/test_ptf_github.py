"""Exercise both GitHub PTF commands offline, with a real signed staging archive."""
from contextlib import redirect_stderr, redirect_stdout
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_ptf_service import ARCH, OTHER_ARCH, build_ptf_server, fixture, payload, service
from l400_github_http import NotFound


COMMIT = "c" * 40
TAG = f"ptf-PTF001-0.2.0-0.2.1-degraded-{ARCH}"
TOKEN = "synthetic-ptf-token"


class Releases:
    """In-memory remote. No real HTTP, implicit latest, edits or deletions."""
    def __init__(self, tag=TAG):
        self.tag = tag
        self.release = None
        self.commit = None
        self.assets = []
        self.contents = {}
        self.downloads = []
        self.writes = []
        self.pages = {1: []}

    def api(self, method, path, data=None):
        if method == "GET":
            if path in ("/releases/tags/" + self.tag, "/releases/123"):
                if self.release is None:
                    raise NotFound()
                return dict(self.release)
            if path == "/git/ref/tags/" + self.tag:
                if self.commit is None:
                    raise NotFound()
                return {"object": {"type": "commit", "sha": self.commit}}
            if path == "/releases/123/assets?per_page=100":
                return [dict(asset) for asset in self.assets]
            if path.startswith("/releases?per_page=100&page="):
                return self.pages[int(path.rsplit("=", 1)[1])]
        self.writes.append((method, path, data))
        if method == "POST" and path == "/releases" and self.release is None:
            self.release = {"prerelease": False, **data, "id": 123}
        elif method == "PATCH" and path == "/releases/123" and self.release["draft"]:
            self.release.update(data)
            self.commit = self.release["target_commitish"]
        else:
            raise AssertionError(f"Unexpected GitHub operation: {method} {path}")
        return dict(self.release)

    def upload(self, release_id, name, content):
        if release_id != 123 or not self.release["draft"] or name in self.contents:
            raise AssertionError("Expected a new draft asset")
        self.contents[name] = content
        asset = dict(id=1000 + len(self.assets), name=name, state="uploaded",
                     size=len(content), digest="sha256:" + payload.sha(content))
        self.assets.append(asset)
        return dict(asset)

    def download(self, asset_id, size, limit):
        asset = next(a for a in self.assets if a["id"] == asset_id)
        name = asset["name"]
        if size != asset["size"] or limit > service.LIMITS[name] or not 0 < size <= limit:
            raise AssertionError("Download without validated per-asset limits")
        self.downloads.append(name)
        return self.contents[name]

    def seed(self, inputs):
        self.release = dict(id=123, tag_name=self.tag, draft=True, prerelease=False, target_commitish=COMMIT)
        for name, data in inputs.items():
            self.upload(123, name, data)
        self.release["draft"] = False
        self.commit = COMMIT


class GitHubPTF(fixture.InstalledFixture):
    def setUp(self):
        super().setUp()
        self.source = self.root / "source"
        self.source.mkdir()
        self.output = self.root / "output"
        self.policy = self.root / "policy"
        self.policy.write_text(f"L400-PTF-TRUST-V1\nallow {self.fingerprint}\n")
        self.policy.chmod(0o600)
        self.token = self.root / "token"
        self.token.write_text(TOKEN + "\n")
        self.token.chmod(0o600)
        for name, content in self.inputs.items():
            (self.source / name).write_bytes(content)
        self.sha = payload.sha(self.inputs["package.tar.gz"])
        self.remote = Releases()

    def command(self, action, success=False, failure_code=1, **overrides):
        args = dict(id="PTF001", origin="0.2.0", target="0.2.1", arch=ARCH, profile="degraded",
                    trust_policy=self.policy, validator=self.validator, sha256=self.sha)
        if action == "github-publish":
            args.update(source=self.source, commit=COMMIT, token_file=self.token)
        else:
            args.update(output=self.output)
        args.update(overrides)
        argv = ["l400-ptf-server", action]
        for key, value in args.items():
            if value is not None:
                argv.extend(["--" + key.replace("_", "-"), str(value)])
        out, err = io.StringIO(), io.StringIO()
        mode = os.umask(0o077)
        try:
            with patch.object(sys, "argv", argv), redirect_stdout(out), redirect_stderr(err), \
                    patch.object(service.github.GitHub, "api", self.remote.api), \
                    patch.object(service.github.GitHub, "download", self.remote.download), \
                    patch.object(service.github.GitHub, "upload", self.remote.upload), \
                    patch("socket.create_connection", side_effect=AssertionError("Unexpected network access")):
                if success:
                    service.main()
                else:
                    with self.assertRaises(SystemExit) as failure:
                        service.main()
                    self.assertEqual(failure.exception.code, failure_code, err.getvalue())
        finally:
            os.umask(mode)
        for secret in (TOKEN, "PRIVATE KEY", "Traceback"):
            self.assertNotIn(secret, out.getvalue() + err.getvalue())
        if success:
            receipt = json.loads(out.getvalue())
            self.assertEqual(receipt["application"], "NOT_AUTHORIZED")
            self.assertEqual(receipt["tag"], self.remote.tag)
            self.assertEqual(receipt["repository"], "maese-com-ar/linux400")
            self.assertEqual(receipt["release_id"], 123)
            self.assertEqual(receipt["sha256"], args["sha256"])
            self.assertEqual(receipt["asset_ids"], {a["name"]: a["id"] for a in self.remote.assets})
            if action == "github-publish":
                self.assertEqual(receipt["commit"], COMMIT)
        else:
            self.assertEqual(out.getvalue(), "")
        self.assertFalse(list(self.root.glob(".l400-ptf-*")))

    def test_signed_round_trip_and_no_overwrite(self):
        self.command("github-publish", success=True)
        remote = self.remote
        self.assertEqual(remote.contents, self.inputs)
        self.assertCountEqual(remote.downloads, self.inputs.keys())
        self.assertEqual([op[0] for op in remote.writes], ["POST", "PATCH"])
        draft, final = [op[2] for op in remote.writes]
        self.assertIs(draft["draft"], True)
        self.assertEqual(draft["target_commitish"], COMMIT)
        self.assertEqual(draft["tag_name"], TAG)
        self.assertIs(final["draft"], False)
        self.assertEqual(final["make_latest"], "false")
        remote.writes.clear()
        self.command("github-publish")
        self.command("github-fetch", token_file=self.token, success=True)
        self.assertEqual(payload.from_volume(self.output), self.inputs)
        self.command("github-fetch")
        self.assertEqual(payload.from_volume(self.output), self.inputs)
        self.assertFalse(remote.writes)

    def test_distribution_tags_do_not_replace_the_legacy_ptf_namespace(self):
        self.remote.pages[1] = [dict(id=i + 1, tag_name=tag, draft=False) for i, tag in enumerate(
            ('release/0.3.0-alpha.2', 'v0.3.0-alfa.3', 'v0.3.0-beta.1', 'v0.3.0-ga', 'v0.3.0'))]
        self.command("github-publish", success=True)
        self.assertEqual(self.remote.release["tag_name"], TAG)
        self.command("github-fetch", success=True)
        self.assertEqual(payload.from_volume(self.output), self.inputs)

    def test_signed_preview_patch_uses_numeric_base_without_token(self):
        self.token.unlink()
        inputs = self.package(origin="0.3.0", target="0.3.1")
        self.remote = Releases(f"ptf-PTF001-0.3.0-0.3.1-degraded-{ARCH}")
        self.remote.seed(inputs)
        self.command("github-fetch", success=True, origin="0.3.0", target="0.3.1",
                     sha256=payload.sha(inputs["package.tar.gz"]))
        self.assertEqual(payload.from_volume(self.output), inputs)
        self.assertFalse(self.remote.writes)

    def test_missing_publish_token_and_invalid_explicit_tokens_fail_before_network(self):
        self.token.chmod(0o644)
        with patch.object(self.remote, "api", side_effect=AssertionError("Unexpected GitHub request")):
            self.command("github-publish", token_file=None, failure_code=2)
            self.command("github-publish")
            self.command("github-fetch", token_file=self.token)
        self.assertFalse(self.output.exists())
        self.assertFalse(self.remote.writes)

    def test_fetch_load_apply_and_rollback_on_installed_tree(self):
        self.remote.seed(self.inputs)
        self.command("github-fetch", success=True)
        with self.open() as state:
            self.assertEqual(state.current, "0.2.0")
            state.signer(self.fingerprint, False)
            state.load(payload.from_volume(self.output))
            state.change("APYPTF", "PTF001", deferred=True)
        self.startup("0.2.1", 1)
        with self.open() as state:
            state.change("RMVPTF", "PTF001")
        self.startup("0.2.0", 0)

    def test_isolated_station_contains_both_commands(self):
        tool = self.root / "l400-ptf-server"
        build_ptf_server.build(tool)
        for action in ("github-fetch", "github-publish"):
            help_text = subprocess.check_output([sys.executable, "-I", "-B", tool, action, "--help"], timeout=10)
            self.assertIn(b"--token-file", help_text)
            self.assertIn(b"--trust-policy", help_text)

    def test_existing_draft_on_second_page_prevents_publication(self):
        self.remote.pages[1] = [dict(id=i + 1, tag_name=f"other-{i}", draft=True) for i in range(100)]
        self.remote.pages[2] = [dict(id=132, tag_name=TAG, draft=True)]
        self.command("github-publish")
        self.assertFalse(self.remote.writes)

    def test_existing_git_tag_and_invalid_local_inputs_never_create_a_release(self):
        self.remote.commit = "b" * 40
        self.command("github-publish")
        self.remote.commit = None
        for fields in [dict(sha256="0" * 64), dict(id="OTHER"), dict(target="0.2.2"),
                       dict(origin="0.1.0"), dict(arch=OTHER_ARCH), dict(commit="main")]:
            with self.subTest(fields=fields):
                self.command("github-publish", **fields)
        (self.source / "signature").write_bytes(bytes(64))
        self.command("github-publish")
        self.assertFalse(self.remote.writes)

    def test_too_large_signed_inputs_are_refused_before_upload(self):
        for size in (payload.LIMIT + 1, 2_000_000_001):
            with self.subTest(size=size), (self.source / "package.tar.gz").open("wb") as stream:
                stream.truncate(size)
                self.command("github-publish")
                self.assertFalse(self.remote.writes)

    def test_incomplete_or_modified_uploads_stay_drafts(self):
        for action in ("upload", "download"):
            with self.subTest(action=action):
                self.remote = Releases()
                error = {"side_effect": TimeoutError()} if action == "upload" else {"return_value": b"changed"}
                with patch.object(self.remote, action, **error):
                    self.command("github-publish")
                self.assertIs(self.remote.release["draft"], True)
                self.assertIsNone(self.remote.commit)
                self.assertEqual([op[0] for op in self.remote.writes], ["POST"])

    def test_draft_changed_during_readback_is_never_published(self):
        for change in ("commit", "asset", "digest", "tag"):
            with self.subTest(change=change):
                self.remote = Releases()
                download = self.remote.download

                def mutate(*args):
                    data = download(*args)
                    if change == "commit":
                        self.remote.release["target_commitish"] = "b" * 40
                    elif change == "asset":
                        self.remote.assets[0]["id"] = 999
                    elif change == "digest":
                        self.remote.assets[0]["digest"] = "sha256:" + "0" * 64
                    else:
                        self.remote.commit = "b" * 40
                    return data

                with patch.object(self.remote, "download", side_effect=mutate):
                    self.command("github-publish")
                self.assertEqual([op[0] for op in self.remote.writes], ["POST"])

    def test_signer_revoked_during_readback_cannot_publish(self):
        download = self.remote.download

        def revoke(*args):
            data = download(*args)
            self.policy.write_text(f"L400-PTF-TRUST-V1\nrevoke {self.fingerprint}\n")
            return data

        with patch.object(self.remote, "download", side_effect=revoke):
            self.command("github-publish")
        self.assertCountEqual(self.remote.downloads, self.inputs.keys())
        self.assertIs(self.remote.release["draft"], True)
        self.assertIsNone(self.remote.commit)

    def test_changed_publication_never_reports_success_or_retries(self):
        for change in ("tag", "asset"):
            with self.subTest(change=change):
                self.remote = Releases()
                api = self.remote.api

                def move(method, path, data=None):
                    result = api(method, path, data)
                    if method == "PATCH":
                        if change == "tag":
                            self.remote.commit = "b" * 40
                        else:
                            self.remote.assets.pop()
                    return result

                with patch.object(self.remote, "api", side_effect=move):
                    self.command("github-publish")
                self.assertEqual([op[0] for op in self.remote.writes], ["POST", "PATCH"])
                self.assertIs(self.remote.release["draft"], False)

    def test_release_metadata_is_checked_before_installable_output(self):
        for field, value in (("tag_name", "unexpected"), ("draft", True), ("prerelease", True)):
            with self.subTest(field=field):
                self.remote = Releases()
                self.remote.seed(self.inputs)
                self.remote.release[field] = value
                self.command("github-fetch")
                self.assertFalse(self.output.exists())
                self.assertFalse(self.remote.writes)

    def test_oversized_assets_never_download(self):
        for name, bad in [("package.tar.gz", payload.LIMIT + 1), ("package.tar.gz", 2_000_000_001),
                          ("signature", 65), ("public.pem", 8193)]:
            with self.subTest(name=name, size=bad):
                self.remote = Releases()
                self.remote.seed(self.inputs)
                next(a for a in self.remote.assets if a["name"] == name)["size"] = bad
                self.command("github-fetch")
                self.assertFalse(self.remote.downloads)
                self.assertFalse(self.output.exists())

    def test_no_api_digest_still_requires_exact_independently_pinned_package(self):
        self.remote.seed(self.inputs)
        for asset in self.remote.assets:
            asset.pop("digest")
        self.command("github-fetch", sha256="0" * 64)
        self.assertFalse(self.output.exists())
        self.command("github-fetch", success=True)
        self.assertEqual(payload.from_volume(self.output), self.inputs)

    def test_incomplete_or_changed_assets_never_publish_locally(self):
        for change in ("missing", "duplicate", "extra", "repeated-id", "partial", "digest", "body"):
            with self.subTest(change=change):
                self.remote = Releases()
                self.remote.seed(self.inputs)
                assets = self.remote.assets
                if change == "missing":
                    assets.pop()
                elif change == "duplicate":
                    assets[1]["name"] = assets[0]["name"]
                elif change == "repeated-id":
                    assets[1]["id"] = assets[0]["id"]
                elif change == "extra":
                    assets.append(dict(assets[0], name="other", id=999))
                elif change == "partial":
                    assets[0]["state"] = "starter"
                elif change == "digest":
                    assets[0]["digest"] = "sha256:" + "0" * 64
                else:
                    self.remote.contents["package.tar.gz"] += b"trailing"
                self.command("github-fetch")
                self.assertFalse(self.output.exists())
                self.assertFalse(self.remote.writes)

    def test_unauthorized_package_or_revoked_signer_rejected(self):
        bad = self.package(directory="/opt/l400/other")
        for inputs in (bad, dict(self.inputs, signature=bytes(64)), self.inputs):
            self.remote = Releases()
            self.remote.seed(inputs)
            if inputs is self.inputs:
                self.policy.write_text(f"L400-PTF-TRUST-V1\nrevoke {self.fingerprint}\n")
            self.command("github-fetch", sha256=payload.sha(inputs["package.tar.gz"]))
            self.assertFalse(self.output.exists())


if __name__ == "__main__":
    os.umask(0o077)
    if sys.argv[1:2] == ["--validator"]:
        GitHubPTF.validator = Path(sys.argv[2]).resolve(strict=True)
        del sys.argv[1:3]
    unittest.main()
