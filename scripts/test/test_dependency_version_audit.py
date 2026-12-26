"""Audit actual TOML declarations against finite official-response fixtures."""
import contextlib
import importlib.util
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock
from urllib.error import HTTPError, URLError


SCRIPT = Path(__file__).resolve().parents[1] / "dev/audit_dependency_versions.py"
SPEC = importlib.util.spec_from_file_location("dependency_version_audit", SCRIPT)
AUDIT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(AUDIT)


class DependencyVersionAuditTests(unittest.TestCase):
    def test_fetch_retries_only_timeouts_on_the_same_source(self):
        source = "https://example.invalid/release"
        stalled = mock.MagicMock()
        stalled.__enter__.return_value.read.side_effect = TimeoutError("read timed out")
        with mock.patch.object(AUDIT, "urlopen", side_effect=[
                URLError(TimeoutError("TLS timed out")), stalled, io.BytesIO(b"release")]) as opened:
            self.assertEqual(AUDIT.fetch(source), b"release")
            self.assertEqual(opened.call_count, 3)
            for call in opened.call_args_list:
                self.assertEqual(call.args[0].full_url, source)
                self.assertEqual(call.kwargs["timeout"], 30)
        stalled.__exit__.assert_called_once()

    def test_fetch_bounds_retries_and_preserves_the_final_failure(self):
        source = "https://example.invalid/release"
        for error, attempts in [
                (TimeoutError("read timed out"), 3),
                (URLError(TimeoutError("TLS timed out")), 3),
                (URLError("certificate validation failed"), 1),
                (HTTPError(source, 403, "forbidden", {}, None), 1),
                (HTTPError(source, 429, "rate limited", {}, None), 1)]:
            if isinstance(error, HTTPError):
                self.addCleanup(error.close)
            with self.subTest(error=error), mock.patch.object(
                    AUDIT, "urlopen", side_effect=error) as opened:
                with self.assertRaises(type(error)) as failure:
                    AUDIT.fetch(source)
                self.assertIs(failure.exception, error)
                self.assertEqual(opened.call_count, attempts)

    def test_native_input_failures_are_actionable(self):
        with mock.patch.object(AUDIT.native_sources, "audit", return_value={"llvm": {"current": False}}):
            code, report = self.audit(extra=("--native-inputs",))
            self.assertEqual(code, 1)
            self.assertIn("native/llvm", report["unresolved"])
        with mock.patch.object(AUDIT.native_sources, "audit", side_effect=ValueError("missing")):
            code, report = self.audit(extra=("--native-inputs",))
            self.assertEqual(code, 1)
            self.assertIn("native/pins", report["unresolved"])
            self.assertEqual(report["native_inputs"]["pins"]["error"], "missing")

    def test_latest_redirect_must_be_a_single_location_and_is_never_followed(self):
        with mock.patch.object(AUDIT, "HTTPSConnection") as client:
            conn = client.return_value
            response = conn.getresponse.return_value
            response.status = 302
            release = "https://github.com/tianocore/edk2/releases/tag/edk2-stable202611"
            response.headers.get_all.return_value = [release]
            self.assertEqual(AUDIT.release_redirect("tianocore/edk2"), release)
            client.assert_called_once_with("github.com", timeout=30)
            conn.request.assert_called_once_with("GET", "/tianocore/edk2/releases/latest",
                                                 headers=mock.ANY)
            conn.close.assert_called_once()
            for code, values in ((302, []), (302, [release, release]), (200, [release]), (403, [])):
                conn.reset_mock()
                response.status = code
                response.headers.get_all.return_value = values
                with self.assertRaises(ValueError):
                    AUDIT.release_redirect("tianocore/edk2")
                conn.close.assert_called_once()

    def test_native_berkeley_release_and_archive_must_both_match(self):
        bdb = AUDIT.berkeleydb_sdk
        source = bdb.source("18.1.40")
        def check(versions=("18_1_40",), formula="18.1.40", url=source, sha=bdb.ARCHIVE_SHA256):
            page = "".join("https://download.oracle.com/otndocs/products/berkeleydb/html/"
                           f'changelog_{v}.html"' for v in versions)
            info = {"versions": {"stable": formula}, "urls": {"stable": {"url": url, "checksum": sha}}}
            return bdb.audit({bdb.DOWNLOADS: page.encode(), bdb.FORMULA: json.dumps(info).encode()}.__getitem__)

        self.assertTrue(check(("18_1_9", "18_1_40", "19_0_1_preview"))["current"])
        for result in (check(()), check(("18_1_41", "18_1_40")), check(formula="18.1.39"),
                       check(sha="0" * 64), check(url="https://example.invalid/db.tar.gz")):
            self.assertFalse(result["current"])
        with mock.patch.object(bdb, "audit", return_value={"current": False}):
            code, report = self.audit(extra=("--berkeleydb",))
            self.assertEqual(code, 1)
            self.assertIn("berkeleydb", report["unresolved"])

    def test_berkeley_builder_refuses_unknown_bytes_or_existing_output_before_build(self):
        bdb = AUDIT.berkeleydb_sdk
        with tempfile.TemporaryDirectory() as temp, mock.patch.object(bdb.subprocess, "run") as run:
            root = Path(temp)
            archive, output = root / "source", root / "sdk"
            archive.write_bytes(b"wrong archive")
            with self.assertRaisesRegex(ValueError, "source SHA-256"):
                bdb.prepare(archive, output, 1)
            self.assertFalse(output.exists())
            with self.assertRaises(ValueError):
                bdb.prepare(archive, output, 0)
            output.symlink_to(root / "absent")
            with self.assertRaises(FileExistsError):
                bdb.prepare(archive, output, 1)
            run.assert_not_called()

    def test_release_sdk_ignores_previews_and_reports_missing_indexes(self):
        sources = {value[1]: name for name, value in AUDIT.RELEASE_TOOLS.items()}

        def fetch(url):
            if sources[url] == "cpio":
                return b'href="cpio-2.15.tar.gz" href="cpio-2.16-rc.tar.xz"'
            if sources[url] == "openssl":
                raise OSError("not available")
            if sources[url] == "python":
                return b'href="/Python-3.99.1a1.tar.xz" href="/Python-3.15.3.tar.xz"'
            return b'href="git-2.98.0.tar.xz" href="git-2.101.0.tar.xz" href="git-3.0.0-rc0.tar.xz"'
        result = AUDIT.release_tools(fetch)
        self.assertEqual(result["git"]["latest_stable"], "2.101.0")
        self.assertFalse(result["git"]["current"])
        self.assertEqual(result["python"]["latest_stable"], "3.15.3")
        self.assertTrue(result["cpio"]["current"])
        self.assertIn("error", result["openssl"])
        self.assertFalse(result["openssl"]["current"])


    def audit(self, declaration="1.0.154", llvm="231.0.6", change=False, extra=(), native="1.99.1"):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "libl400").mkdir()
            (root / "cl_compiler/clc").mkdir(parents=True)
            (root / "Cargo.toml").write_text('[workspace]\nmembers=["libl400"]\n')
            (root / "libl400/Cargo.toml").write_text(
                '[package]\nname="fixture"\nversion="0.1.0"\n'
                f'[dependencies]\nserde_json="{declaration}"\n'
            )
            (root / "cl_compiler/clc/Cargo.toml").write_text(
                '[package]\nname="clc"\nversion="0.1.0"\n[dependencies]\n'
                'inkwell={version="0.11.0",features=["llvm23-1"]}\n'
                f'llvm-sys={{version="{llvm}"}}\n'
            )
            lock = ('version=4\n[[package]]\nname="serde_json"\nversion="1.0.154"\n'
                    '[[package]]\nname="inkwell"\nversion="0.11.0"\n'
                    '[[package]]\nname="llvm-sys"\nversion="231.0.6"\n')
            (root / "Cargo.lock").write_text(lock)
            (root / "cl_compiler/Cargo.toml").write_text('[workspace]\nmembers=["clc"]\n')
            (root / "cl_compiler/Cargo.lock").write_text(lock)
            (root / "rust-toolchain.toml").write_text('[toolchain]\nchannel="1.99.1"\n')
            if native is not None:
                (root / "scripts/ci").mkdir(parents=True)
                pin = root / "scripts/ci/rust.version"
                if native == "symlink":
                    (root / "elsewhere").write_text("1.99.1\n")
                    pin.symlink_to(root / "elsewhere")
                else:
                    pin.write_text(native + "\n")
            versions = {"serde_json": "1.0.154", "inkwell": "0.11.0", "llvm-sys": "231.0.6"}

            def fetch(url):
                if url == "https://static.rust-lang.org/dist/channel-rust-stable.toml":
                    if change:
                        (root / "libl400/Cargo.toml").write_text("# changed while resolving\n")
                    return (b'date="2026-10-15"\n[pkg.rust]\n'
                            b'version="1.99.1 (58cf8f9c3 2026-10-13)"\n')
                prefix = "https://crates.io/api/v1/crates/"
                self.assertTrue(url.startswith(prefix), url)
                return json.dumps({"crate": {"max_stable_version": versions[url[len(prefix):]]}}).encode()

            output = root / "result.json"
            with contextlib.chdir(root), mock.patch.object(AUDIT, "fetch", side_effect=fetch), \
                    mock.patch.object(AUDIT.subprocess, "check_output",
                                      return_value="rustc 1.99.1 (58cf8f9c3 2026-10-13)\n"), \
                    mock.patch.object(sys, "argv", [str(SCRIPT), "--output", str(output), *extra]), \
                    contextlib.redirect_stdout(io.StringIO()):
                code = AUDIT.main()
            report = json.loads(output.read_text())
            return code, report

    def test_latest_bare_and_exact_pins_are_equivalent_without_rewriting_declarations(self):
        for declaration in ["1.0.154", "=1.0.154", "= 1.0.154", " =1.0.154 "]:
            with self.subTest(declaration=declaration):
                code, report = self.audit(declaration)
                self.assertEqual(code, 0, report["unresolved"])
                self.assertEqual(report["unresolved"], [])
                crate = next(c for c in report["crates"] if c["crate"] == "serde_json")
                self.assertTrue(crate["declarations_current"])
                self.assertEqual(crate["declared"][0]["version"], declaration)

    def test_reports_fingerprints_and_fails_when_inputs_drift(self):
        code, report = self.audit(change=True)
        self.assertEqual(code, 1)
        self.assertEqual(report["unresolved"], ["inputs changed during audit"])
        self.assertTrue(report["started_at"].endswith("+00:00"))
        self.assertLessEqual(report["started_at"], report["finished_at"])
        self.assertEqual(set(report["inputs_sha256"]), {
            "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "cl_compiler/Cargo.toml", "cl_compiler/Cargo.lock",
            "cl_compiler/clc/Cargo.toml", "libl400/Cargo.toml", "scripts/ci/rust.version"})

    def test_requested_alpine_check_is_required_and_included_in_exit_status(self):
        code, report = self.audit(extra=("--alpine-cache", "empty"))
        self.assertEqual(code, 1)
        self.assertEqual(report["unresolved"], ["alpine/inputs"])
        self.assertIn("error", report["alpine"]["inputs"])

    def test_native_ci_toolchain_has_to_match_the_workspace_pin(self):
        for version in ("1.99.0", "1.99.1-nightly", "1.99.1\n1.99.2", "symlink", None):
            with self.subTest(version=version):
                code, report = self.audit(native=version)
                self.assertNotEqual(code, 0)
                self.assertEqual(report["unresolved"], ["rust"])
                if version and version != "symlink":
                    self.assertEqual(report["rust"]["oracle_native_pin"], version)
                    self.assertIn("scripts/ci/rust.version", report["inputs_sha256"])

    def test_strict_mode_fails_on_confirmed_constraints_and_still_reports_them(self):
        items = [dict(crate="old", version="1.0.0", current=False, constraints={"Cargo.lock": {}})]
        with mock.patch.object(AUDIT.locked_registry, "audit", return_value=items), \
                mock.patch.object(AUDIT, "check_lock", return_value={"current": True}):
            for flag, expected in [("--check-locks", 0), ("--require-latest", 1)]:
                code, report = self.audit(extra=(flag,))
                self.assertEqual(code, expected)
                self.assertEqual(report["requires_adaptation"], ["old@1.0.0"])
                self.assertEqual(report["registry_versions"], items)
                self.assertIs(report["all_registry_versions_current"], False)
                self.assertEqual(len(report["lock_checks"]), 2)
            items[0] = dict(crate="old", version="1.0.0", current=False, error="unknown")
            code, report = self.audit(extra=("--check-locks",))
            self.assertEqual((code, report["unresolved"]), (1, ["registry/old@1.0.0"]))

    def test_registry_paths_and_sources_do_not_leak_local_or_foreign_names(self):
        index = AUDIT.locked_registry
        for crate, path in [("a", "1/a"), ("Cc", "2/cc"), ("syn", "3/s/syn"),
                            ("BTree", "bt/re/btree")]:
            self.assertEqual(index.source(crate), "https://index.crates.io/" + path)
        with self.assertRaises(ValueError):
            index.source("../other")
        fetch = mock.Mock()
        result = index.audit({"Cargo.lock": [dict(name="local", version="1.0.0"),
                                             dict(name="foreign", version="2.0.0", source="git+other")]}, fetch)
        self.assertEqual(len(result), 1)
        self.assertIn("Unknown package source", result[0]["error"])
        fetch.assert_not_called()

    def test_newer_registry_major_requires_confirmed_parent_in_each_lock(self):
        index = AUDIT.locked_registry
        package = dict(name="foo", version="1.2.0", source=index.INDEX, checksum="a"*64)
        locks = {"Cargo.lock": [package, dict(package, version="10.1.0+rev")], "nested/Cargo.lock": [package]}
        source = b"\n".join(json.dumps(dict(name="foo", vers=v, yanked=y, cksum="a"*64)).encode()
                            for v, y in [("1.2.0", False), ("10.1.0+rev", False), ("20.0.0-rc.1", False),
                                         ("11.0.0", True), ("9.0.1", False)])
        fetch = mock.Mock(return_value=source)
        stderr = ('error: failed to select a version for the requirement `foo = "^1.2"`\n'
                  "candidate versions found which didn't match: 10.1.0+rev\n"
                  "location searched: crates.io index\nrequired by package `parent v1.2.1`\n")
        with mock.patch.object(index.subprocess, "run") as cargo:
            cargo.return_value = mock.Mock(stderr=stderr, returncode=101)
            old, new = index.audit(locks, fetch)
            self.assertEqual(old["latest_stable"], "10.1.0+rev")
            self.assertEqual(old["constraints"], {
                lock: {"requirement": "^1.2", "parent": "parent", "version": "1.2.1"} for lock in locks})
            self.assertFalse(old["current"])
            self.assertTrue(new["current"])
            fetch.assert_called_once()
            self.assertEqual(cargo.call_count, 2)
            for call in cargo.call_args_list:
                self.assertIn("--dry-run", call.args[0])
                self.assertIn("--offline", call.args[0])
                self.assertEqual(call.args[0][-4:], ["--package", "foo@1.2.0", "--precise", "10.1.0+rev"])
            for status, message in [(0, ""), (101, "network error"), (101, stderr.replace("foo", "other")),
                                    (101, stderr.replace("10.1.0+rev", "1.1.0"))]:
                cargo.return_value = mock.Mock(stderr=message, returncode=status)
                failed = index.audit(locks, fetch)[0]
                self.assertIn("error", failed)
                self.assertNotIn("constraints", failed)

    def test_every_lock_checksum_and_published_stable_version_must_match(self):
        index = AUDIT.locked_registry
        package = dict(name="a", version="1.0.0", source=index.INDEX, checksum="a"*64)
        record = dict(name="a", vers="1.0.0", cksum="a"*64, yanked=False)
        locks = {"Cargo.lock": [package], "sibling/Cargo.lock": [package.copy()]}
        for bad in (dict(yanked=True), dict(name="b"), dict(vers="1.1.0"), dict(cksum="c"*64)):
            body = json.dumps({**record, **bad}).encode()
            result, = index.audit(locks, lambda _: body)
            self.assertIn("error", result)
        locks["sibling/Cargo.lock"][0]["checksum"] = "d"*64
        result, = index.audit(locks, lambda _: json.dumps(record).encode())
        self.assertIn("checksum", result["error"])
        result, = index.audit(locks, mock.Mock(side_effect=TimeoutError("timed out")))
        self.assertEqual(result["error"], "timed out")

    def test_old_exact_pin_stays_unresolved(self):
        code, report = self.audit("=1.0.153")
        self.assertEqual(code, 1)
        self.assertEqual(report["unresolved"], ["serde_json"])

    def test_other_requirements_are_not_accepted_by_stripping_arbitrary_comparators(self):
        for declaration in [">=1.0.154", "<1.0.154", ">1.0.154", "*", "==1.0.154"]:
            with self.subTest(declaration=declaration):
                code, report = self.audit(declaration)
                self.assertEqual(code, 1)
                self.assertEqual(report["unresolved"], ["serde_json"])

    def test_obsolete_llvm_abi_is_no_longer_an_exception(self):
        code, report = self.audit("=1.0.154", "=221.1.1")
        self.assertEqual(code, 1)
        self.assertEqual(report["unresolved"], ["llvm-sys"])
        llvm = next(c for c in report["crates"] if c["crate"] == "llvm-sys")
        self.assertFalse(llvm["declarations_current"])
        self.assertNotIn("exception", llvm)
        self.assertEqual(llvm["declared"][0]["version"], "=221.1.1")

    def test_standalone_target_build_alias_and_inherited_dependencies(self):
        with tempfile.TemporaryDirectory() as temporary, contextlib.chdir(temporary):
            for folder in ["standalone", "target/artifacts", "output/build", ".git/work"]:
                path = Path(folder) / "Cargo.toml"
                path.parent.mkdir(parents=True)
                path.write_text('[workspace.dependencies]\nserde="1.0.230"\n'
                                '[dependencies]\nserde.workspace=true\ncore.path="../core"\n'
                                '[target.\'cfg(unix)\'.build-dependencies]\n'
                                'alias={package="cc",version="1.15.0"}\n')
            self.assertEqual(list(AUDIT.cargo_files()), [Path("standalone/Cargo.toml")])
            direct = list(AUDIT.direct_dependencies(Path("standalone/Cargo.toml")))
            self.assertEqual([(n, d["version"]) for n, d in direct],
                             [("serde", "1.0.230"), ("cc", "1.15.0")])

    def test_read_only_cargo_resolution_distinguishes_changes_limits_and_errors(self):
        for diagnostic, success, current in [
            ("Locking 0 packages to highest compatible versions\n"
             "   Unchanged generic-array v0.14.7 (available: v0.14.9)", True, True),
            ("Locking 1 package\nUpdating cc v1.0.1 -> v1.0.2", True, False),
            ("registry unavailable", False, False),
            ("unknown output format", True, False),
        ]:
            with self.subTest(diagnostic=diagnostic), mock.patch.object(AUDIT.subprocess, "run") as run:
                run.return_value = mock.Mock(stdout="", stderr=diagnostic, returncode=0 if success else 1)
                result = AUDIT.check_lock(Path("nested/Cargo.lock"))
                self.assertEqual(result["current"], current)
                self.assertIn("--dry-run", run.call_args.args[0])
                self.assertIn("nested/Cargo.toml", run.call_args.args[0])
                self.assertEqual(bool(result["constrained"]), "Unchanged" in diagnostic)
                self.assertEqual(bool(result["changes"]), "Updating cc" in diagnostic)



class AlpineVersionTests(unittest.TestCase):
    version = "3.25.1"
    image = "sha256:" + "f" * 64

    def setUp(self):
        folder = self.enterContext(tempfile.TemporaryDirectory())
        self.enterContext(contextlib.chdir(folder))
        self.cache = Path("private")
        self.responses = {}
        AUDIT.ALPINE_BASE.parent.mkdir(parents=True)
        base = 'ALPINE_RELEASE="${ALPINE_RELEASE:-' + self.version + '}"\n'
        for arch, digest in (("x86_64", "a" * 64), ("aarch64", "b" * 64)):
            base += f"    {self.version}/{arch}) MINIROOT_SHA256={digest} ;;\n"
            release = (f"---\n-\n  title: Mini root filesystem\n  desc: |\n    Example.\n"
                       f"  branch: v3.25\n  arch: {arch}\n  version: {self.version}\n"
                       f"  flavor: alpine-minirootfs\n  file: alpine-minirootfs-{self.version}-{arch}.tar.gz\n"
                       f"  sha256: {digest}\n-\n  flavor: alpine-standard\n")
            self.responses[self.url(arch)] = release.encode()
        AUDIT.ALPINE_BASE.write_text(base)
        for path in AUDIT.ALPINE_BUILDERS:
            path.write_text(f"image=alpine:{self.version}@{self.image}\n")
        self.image_url = f"https://hub.docker.com/v2/repositories/library/alpine/tags/{self.version}"
        self.responses[self.image_url] = json.dumps({"name": self.version, "digest": self.image}).encode()
        for repo in ("main", "community"):
            rel = f"{repo}/x86_64/APKINDEX.tar.gz"
            path = self.cache / rel
            path.parent.mkdir(parents=True)
            path.write_bytes(repo.encode())
            self.responses[f"{AUDIT.ALPINE_MIRROR}/v3.25/{rel}"] = path.read_bytes()

    @staticmethod
    def url(arch):
        return f"{AUDIT.ALPINE_MIRROR}/latest-stable/releases/{arch}/latest-releases.yaml"

    def failures(self):
        with mock.patch.object(AUDIT, "fetch", side_effect=self.responses.__getitem__):
            checks = AUDIT.check_alpine(self.cache)
        self.assertEqual(set(checks), {"builder", "main", "community", "minirootfs/x86_64", "minirootfs/aarch64"})
        return {k for k, v in checks.items() if not v["current"]}

    def test_matches_both_releases_builders_and_indexes(self):
        self.assertEqual(self.failures(), set())

    def test_detects_new_release_and_digest_changes_on_the_same_tag(self):
        self.responses[self.url("aarch64")] = self.responses[self.url("aarch64")].replace(b"3.25.1", b"3.25.2")
        self.responses[self.url("x86_64")] = self.responses[self.url("x86_64")].replace(b"a" * 64, b"e" * 64)
        self.responses[self.image_url] = self.responses[self.image_url].replace(b"f" * 64, b"c" * 64)
        self.assertEqual(self.failures(), {"minirootfs/aarch64", "minirootfs/x86_64", "builder"})

    def test_rejects_inconsistent_builder_or_cache_and_unavailable_source(self):
        builder = AUDIT.ALPINE_BUILDERS[-1]
        builder.write_text(builder.read_text().replace(self.version, "3.25.0"))
        (self.cache / "main/x86_64/APKINDEX.tar.gz").write_bytes(b"older")
        (self.cache / "community/x86_64/APKINDEX.tar.gz").unlink()
        self.responses.pop(self.url("aarch64"))
        self.assertEqual(self.failures(), {"builder", "main", "community", "minirootfs/aarch64"})

    def test_release_format_drift_wrong_architecture_and_duplicate_fields_fail_closed(self):
        data = self.responses[self.url("x86_64")]
        for bad in (data + data, data.replace(b"  branch:", b"  other:"),
                    data.replace(b"  arch:", b"  arch: x86_64\n  arch:"),
                    data.replace(b"x86_64", b"aarch64"), data.replace(b"v3.25", b"edge")):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                AUDIT.release_info(bad, "x86_64")


if __name__ == "__main__":
    unittest.main()
