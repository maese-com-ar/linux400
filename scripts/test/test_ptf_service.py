"""Signed maintenance delivery using only disposable identities and loopback."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import selectors
import socket
import ssl
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import Mock

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_ptf_maintenance as fixture
from test_ptf_maintenance import invoke, payload, signature

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "scripts/build"), str(ROOT / "l400-ptf-server")]
import build_ptf_server
import l400_ptf_service as service

# The signed fixture uses the native C compiler on both ARM64 and x86_64.
ARCH = os.uname().machine
OTHER_ARCH = "aarch64" if ARCH == "x86_64" else "x86_64"


def identities(root):
    ca = root / "ca.pem"
    signer = root / "ca.key"
    config = root / "openssl.cnf"
    config.write_text("[req]\ndistinguished_name=dn\n[dn]\n")
    cmd = signature.OPENSSL
    invoke(cmd, "req", "-config", config, "-newkey", "ED25519", "-noenc", "-x509", "-subj", "/CN=Test SERVICE CA",
           "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign,cRLSign",
           "-addext", "subjectKeyIdentifier=hash", "-keyout", signer, "-out", ca, "-days", "1")
    for serial, role in enumerate(("server", "client", "other"), start=2):
        key, cert = root / f"{role}.key", root / f"{role}.pem"
        ext = root / "extensions"
        eku = "serverAuth" if role == "server" else "clientAuth"
        ext.write_text("basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\n"
                       f"extendedKeyUsage={eku}\nsubjectAltName=IP:127.0.0.1\nsubjectKeyIdentifier=hash\n"
                       "authorityKeyIdentifier=keyid:always\n")
        csr = invoke(cmd, "req", "-config", config, "-newkey", "ED25519", "-noenc", "-subj", f"/CN={role}", "-keyout", key)
        invoke(cmd, "x509", "-req", "-CA", ca, "-CAkey", signer, "-extfile", ext, "-set_serial", str(serial),
               "-days", "1", "-out", cert, data=csr)
        key.chmod(0o600)


class ServiceFixture:
    def add_tls(self, fields, action):
        party, peer = ("server", "client") if action == "serve" else ("client", "server")
        cert = (self.work / f"{peer}.pem").read_text()
        fields.update(ca=self.work / "ca.pem", cert=self.work / f"{party}.pem",
                      key=self.work / f"{party}.key", address="127.0.0.1", port=self.port,
                      peer_sha256=payload.sha(ssl.PEM_cert_to_DER_cert(cert)))

    @contextmanager
    def offer(self, **overrides):
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            self.port = sock.getsockname()[1]
        with subprocess.Popen(self.command("serve", **overrides), stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                              stdin=subprocess.DEVNULL) as server:
            try:
                with selectors.DefaultSelector() as ready:
                    ready.register(server.stderr, selectors.EVENT_READ)
                    self.assertTrue(ready.select(30))
                    self.assertEqual(server.stderr.readline(), b"SERVICE READY\n")
                yield server
            finally:
                if server.poll() is None:
                    server.kill()
                server.wait(timeout=10)


class Distribution(ServiceFixture, fixture.SignedPackageFixture):
    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.executable = cls.work / "l400-ptf-server"
        build_ptf_server.build(cls.executable)
        (cls.work / "l400-ptf-create").symlink_to(cls.validator)
        identities(cls.work)

    def setUp(self):
        temp = tempfile.TemporaryDirectory(dir=self.work)
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.source = self.root / "source"
        self.output = self.root / "out"
        self.policy = self.root / "policy"
        self.trust("allow")
        self.source.mkdir()
        self.inputs = self.package()
        for name, value in self.inputs.items():
            (self.source / name).write_bytes(value)
        self.expected = payload.sha(self.inputs["package.tar.gz"])
        self.argv = [sys.executable, "-I", "-B", str(self.executable)]

    def trust(self, decision):
        self.policy.write_text(f"L400-PTF-TRUST-V1\n{decision} {self.fingerprint}\n")
        self.policy.chmod(0o600)

    def command(self, action="copy", **overrides):
        fields = dict(id="PTF001", origin="0.2.0", profile="degraded", arch=ARCH,
                      sha256=self.expected, trust_policy=self.policy)
        if action != "fetch":
            fields["source"] = self.source
        if action != "serve":
            fields["output"] = self.output
        if action != "copy":
            self.add_tls(fields, action)
        fields.update(overrides)
        return self.argv + [action] + [v for k, val in fields.items() for v in ("--" + k.replace("_", "-"), str(val))]

    def attempt(self, action="copy", success=False, **overrides):
        result = subprocess.run(self.command(action, **overrides), capture_output=True, timeout=40)
        self.assertEqual(result.returncode, 0 if success else 1, result.stderr)
        self.assertNotIn(b"PRIVATE KEY", result.stderr + result.stdout)
        self.assertNotIn(b"Traceback", result.stderr)
        if success:
            receipt = json.loads(result.stdout)
            self.assertEqual(receipt["sha256"], self.expected)
            self.assertEqual(receipt["application"], "NOT_AUTHORIZED")
            self.assertEqual(receipt["peer_sha256"] is None, action == "copy")
        else:
            self.assertEqual(result.stdout, b"")

    def test_reproducible_copy_and_rescue_review(self):
        other = self.root / "copy"
        build_ptf_server.build(other)
        self.assertEqual(self.executable.read_bytes(), other.read_bytes())
        self.attempt(success=True)
        self.assertEqual({x.name for x in self.output.iterdir()}, set(self.inputs))
        delivered = payload.from_volume(self.output)
        self.assertEqual(delivered, self.inputs)
        machine = service.MACHINES[ARCH]
        info, _ = payload.review(delivered, {self.fingerprint: "allow"}, "degraded", machine, self.validator)
        self.assertEqual(info["id"], "PTF001")
        with self.assertRaises(ValueError):
            payload.review(delivered, {self.fingerprint: "revoke"}, "degraded", machine, self.validator)
        self.attempt()
        self.assertEqual(payload.from_volume(self.output), self.inputs)

    def test_never_replaces_empty_directory_link_or_public_destination(self):
        self.output.mkdir()
        self.attempt()
        self.assertEqual(list(self.output.iterdir()), [])
        link = self.root / "alias"
        link.symlink_to(self.output)
        self.attempt(output=link)
        self.assertTrue(link.is_symlink())
        self.output.chmod(0o755)
        self.attempt(output=self.output / "new")
        self.assertEqual(list(self.output.iterdir()), [])
        self.assertFalse(list(self.root.glob(".l400-ptf-*")))

    def test_rejected_before_any_publication(self):
        for args in [dict(sha256="0" * 64), dict(id="PTF002"), dict(origin="0.1.0"), dict(arch=OTHER_ARCH)]:
            self.attempt(**args)
        self.trust("revoke")
        self.attempt()
        self.trust("allow")
        self.policy.chmod(0o666)
        self.attempt()
        self.trust("allow")
        (self.source / "signature").write_bytes(b"\0" * 64)
        self.attempt()
        (self.source / "signature").unlink()
        (self.source / "signature").symlink_to(self.private)
        self.attempt()
        self.assertFalse(self.output.exists())

    def test_even_valid_signatures_require_an_installable_target(self):
        bad = self.package(directory="/opt/l400/other")
        for name, value in bad.items():
            (self.source / name).write_bytes(value)
        self.attempt(sha256=payload.sha(bad["package.tar.gz"]))
        self.assertFalse(self.output.exists())

    def test_authenticated_one_shot_transfers(self):
        with self.offer() as server:
            self.attempt("fetch", success=True)
            self.assertEqual(server.wait(15), 0, server.stderr.read())
            self.assertEqual(json.loads(server.stdout.read())["action"], "serve")
        self.assertEqual(payload.from_volume(self.output), self.inputs)

    def test_unexpected_peer_or_request(self):
        for args in [dict(peer_sha256="0" * 64), dict(sha256="0" * 64),
                     dict(cert=self.work / "other.pem", key=self.work / "other.key"),
                     dict(cert=self.work / "server.pem", key=self.work / "server.key")]:
            with self.offer() as server:
                self.attempt("fetch", **args)
                self.assertNotEqual(server.wait(15), 0)
            self.assertFalse(self.output.exists())

    def test_short_read_of_real_tls_connection_never_publishes(self):
        with self.offer() as server:
            ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
            ctx.minimum_version = ssl.TLSVersion.TLSv1_3
            ctx.set_alpn_protocols([service.PROTOCOL])
            ctx.load_verify_locations(self.work / "ca.pem")
            ctx.load_cert_chain(self.work / "client.pem", self.work / "client.key")
            with socket.create_connection(("127.0.0.1", self.port), timeout=15) as sock:
                with ctx.wrap_socket(sock, server_hostname="127.0.0.1") as stream:
                    stream.sendall(b"PTF")
            self.assertNotEqual(server.wait(15), 0)
            self.assertEqual(server.stdout.read(), b"")
        self.assertFalse(self.output.exists())

    def test_sender_rechecks_trust_and_receiver_uses_own_policy(self):
        with self.offer() as server:
            self.trust("revoke")
            self.attempt("fetch")
            self.assertNotEqual(server.wait(15), 0)
        self.trust("allow")
        own = self.root / "local"
        own.write_text(f"L400-PTF-TRUST-V1\nrevoke {self.fingerprint}\n")
        with self.offer() as server:
            self.attempt("fetch", trust_policy=own)
            self.assertEqual(server.wait(15), 0)
        self.assertFalse(self.output.exists())

    def test_no_implicit_listener_or_ambiguous_inputs(self):
        self.port = 40001
        self.attempt("serve", address="0.0.0.0")
        self.attempt("serve", port=22)
        for args in [self.argv, self.command() + ["--id", "OTHER"], self.argv + ["serve"]]:
            result = subprocess.run(args, capture_output=True, timeout=10)
            self.assertEqual(result.returncode, 2)
        self.assertFalse(self.output.exists())


class Protocol(unittest.TestCase):
    def test_bounded_incomplete_and_unexpected_data(self):
        args = Mock(id="PTF", sha256="0" * 64, peer_sha256=payload.sha(b"peer"))
        for sizes, blocks in [((payload.LIMIT + 1, 64, 1), []), ((1, 65, 1), []), ((0, 64, 1), []),
                              ((1, 64, 8193), []), ((3, 64, 1), [b"ab", b""]),
                              ((1, 64, 1), [b"a", b"s" * 64, b"k", b"+"])]:
            stream = Mock()
            stream.selected_alpn_protocol.return_value = service.PROTOCOL
            stream.getpeercert.return_value = b"peer"
            stream.recv.side_effect = [service.LENGTHS.pack(*sizes), *blocks]
            with self.assertRaises(ValueError):
                service.receive(stream, args)
        with self.assertRaises(ValueError):
            service.exact(Mock(), 1, time.monotonic() - 1)


if __name__ == "__main__":
    os.umask(0o077)
    if sys.argv[1:2] == ["--validator"]:
        Distribution.validator = Path(sys.argv[2]).resolve(strict=True)
        del sys.argv[1:3]
    unittest.main()
