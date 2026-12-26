"""Offline PTF GitHub transport checks. Never contact GitHub or use real credentials."""
from email.message import Message
from http.client import HTTPException
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "l400-ptf-server"), str(ROOT / "scripts/runtime")]
import l400_github_http as gh

PUBLIC_REPO = "/repos/maese-com-ar/linux400-releases"


class Reply(io.BytesIO):
    def __init__(self, status=200, data=b"{}", **headers):
        super().__init__(data)
        self.status = status
        self.headers = Message()
        for key, val in headers.items():
            self.headers[key.replace("_", "-")] = val
        self.reads = []

    def read1(self, size):
        self.reads.append(size)
        return super().read1(size)


class GitHubTransport(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.token = Path(temporary.name) / "credential"
        self.token.write_bytes(b"fixture_private_token\n")
        self.token.chmod(0o600)
        self.client = gh.GitHub(self.token)
        self.connections = []
        self.replies = []
        transport = patch.object(gh, "HTTPSConnection", side_effect=self.connect)
        self.https = transport.start()
        self.addCleanup(transport.stop)

    def connect(self, host, timeout):
        self.assertIn(host, ("api.github.com", "uploads.github.com", "release-assets.githubusercontent.com",
                             "objects.githubusercontent.com"))
        self.assertTrue(0 < timeout <= 30)
        conn = Mock()
        conn.getresponse.return_value = self.replies.pop(0)
        self.connections.append((host, conn))
        return conn

    def request(self, index, host, method, path):
        remote, conn = self.connections[index]
        self.assertEqual(host, remote)
        conn.request.assert_called_once()
        self.assertEqual(conn.request.call_args.args, (method, path))
        conn.close.assert_called_once()
        return conn.request.call_args.kwargs

    def test_owned_regular_single_line_token(self):
        for mode in (0o644, 0o660, 0o700, 0o4600):
            self.token.chmod(mode)
            with self.subTest(mode=mode), self.assertRaises(ValueError):
                gh.GitHub(self.token)
        self.token.chmod(0o600)
        for data in (b"", b"bad\nentry", b"hello\rHeader:other", b"Bearer secret", b"\x00", b"x" * 4097):
            self.token.write_bytes(data)
            with self.subTest(data=data[:12]), self.assertRaises(ValueError):
                gh.GitHub(self.token)
        self.token.write_bytes(b"second_fixture_token")
        gh.GitHub(self.token)
        with patch("os.geteuid", return_value=os.geteuid() + 1), self.assertRaises(ValueError):
            gh.GitHub(self.token)
        alias = self.token.with_name("alias")
        alias.symlink_to(self.token)
        with self.assertRaises(ValueError):
            gh.GitHub(alias)
        alias.unlink()
        os.link(self.token, alias)
        with self.assertRaises(ValueError):
            gh.GitHub(self.token)
        self.https.assert_not_called()

    def test_api_pinned_release_and_tag_paths(self):
        tag = "ptf-PTF001-0.3.0-0.3.1-full-x86_64"
        for method, path, data in (
            ("GET", "/releases/tags/" + tag, None), ("GET", "/git/ref/tags/" + tag, None),
            ("GET", "/releases/84/assets?per_page=100", None), ("GET", "/releases/84", None),
            ("POST", "/releases", {"draft": True}), ("PATCH", "/releases/84", {"draft": False}),
        ):
            reply = Reply(201 if method == "POST" else 200, b"[]" if data is None else b'{"id":84}')
            self.replies.append(reply)
            result = self.client.api(method, path, data)
            self.assertTrue(reply.closed)
            self.assertEqual(result, [] if data is None else {"id": 84})
            sent = self.request(-1, "api.github.com", method, PUBLIC_REPO + path)
            self.assertEqual(sent["headers"]["Authorization"], "Bearer fixture_private_token")
            self.assertTrue(sent["headers"]["X-GitHub-Api-Version"])
            self.assertEqual(sent["headers"]["Accept"], "application/vnd.github+json")
            self.assertEqual(json.loads(sent["body"]) if data else sent["body"], data)

    def test_public_read_ignores_environment_and_sends_no_authorization(self):
        tag = "/releases/tags/ptf-PTF001-0.3.0-0.3.1-degraded-aarch64"
        cdn = "release-assets.githubusercontent.com"
        self.replies.extend([Reply(data=b'{"id":7}'), Reply(302, Location=f"https://{cdn}/test"), Reply(data=b"abc")])
        with patch.dict(os.environ, GH_TOKEN="unused", GITHUB_TOKEN="unused"):
            client = gh.GitHub()
            self.assertEqual(client.api("GET", tag), {"id": 7})
            self.assertEqual(client.download(42, 3, 3), b"abc")
        for index, (host, path) in enumerate((("api.github.com", PUBLIC_REPO + tag),
                                              ("api.github.com", PUBLIC_REPO + "/releases/assets/42"),
                                              (cdn, "/test"))):
            request = self.request(index, host, "GET", path)
            self.assertNotIn("Authorization", request["headers"])

    def test_anonymous_client_cannot_publish_or_upload(self):
        client = gh.GitHub()
        with self.assertRaises(ValueError):
            client.api("POST", "/releases", {"draft": True})
        with self.assertRaises(ValueError):
            client.api("PATCH", "/releases/84", {"draft": False})
        with self.assertRaises(ValueError):
            client.upload(14, "signature", b"x" * 64)
        self.https.assert_not_called()

    def test_reject_unexpected_requests_before_connecting(self):
        for method, path, body in (
            ("GET", "https://example.invalid/", None), ("GET", "//example.invalid/", None),
            ("GET", "/releases/tags/../secrets", None), ("GET", "/releases/tags/%2f", None),
            ("GET", "/releases", {}), ("GET", "/secrets", None), ("DELETE", "/releases/84", None),
            ("POST", "/releases/84", {}), ("PATCH", "/releases", {}),
        ):
            with self.subTest(path=path), self.assertRaises(ValueError):
                self.client.api(method, path, body)
        for name, content in (("other", b"x"), ("public.pem", b"x"*8193), ("signature", b"x"*63),
                              ("package.tar.gz", b""), ("package.tar.gz", "wrong type")):
            with self.subTest(name=name), self.assertRaises(ValueError):
                self.client.upload(1, name, content)
        for invalid in (True, -1, 0, "42"):
            with self.assertRaises(ValueError):
                self.client.upload(invalid, "public.pem", b"fixture")
            with self.assertRaises(ValueError):
                self.client.download(invalid, 1, 1)
        self.https.assert_not_called()

    def test_size_limits_apply_in_both_directions(self):
        self.assertEqual(gh.MAX_ASSET_BYTES, 2_000_000_000)
        for size, limit in ((0, 1), (True, 2), (2, True), (2, 1), (gh.payload.LIMIT+1, gh.MAX_ASSET_BYTES),
                            (2_000_000_001, 2_000_000_001)):
            with self.subTest(size=size), self.assertRaises(ValueError):
                self.client.download(1, size, limit)
        with patch.object(gh, "MAX_ASSET_BYTES", 3):
            with self.assertRaises(ValueError):
                self.client.upload(1, "package.tar.gz", b"1234")
            with self.assertRaises(ValueError):
                self.client.download(1, 4, 4)
            self.https.assert_not_called()
            self.replies.extend([Reply(201), Reply(data=b"abc")])
            self.client.upload(1, "package.tar.gz", b"abc")
            self.assertEqual(self.client.download(1, 3, 5), b"abc")

    def test_fixed_upload_endpoint_and_no_upload_redirects(self):
        self.replies.extend([Reply(201, b'{"id":7}'), Reply(302, Location="https://objects.githubusercontent.com/x")])
        blob = b"x" * 64
        self.assertEqual(self.client.upload(14, "signature", blob), {"id": 7})
        sent = self.request(0, "uploads.github.com", "POST", PUBLIC_REPO + "/releases/14/assets?name=signature")
        self.assertEqual(sent["headers"]["Content-Type"], "application/octet-stream")
        self.assertEqual(sent["headers"]["Authorization"], "Bearer fixture_private_token")
        self.assertEqual(sent["body"], blob)
        with self.assertRaises(ValueError):
            self.client.upload(14, "signature", blob)
        self.assertEqual(len(self.connections), 2)

    def test_authenticated_download_redirect_never_forwards_authorization(self):
        for host in gh.ASSET_HOSTS:
            path = "/github-production-release-asset/42?sig=temporary%2Fvalue&x=1"
            self.replies.extend([Reply(302, Location="https://" + host + path), Reply(data=b"abc", Content_Length="3")])
            self.assertEqual(self.client.download(42, 3, 3), b"abc")
            api = self.request(-2, "api.github.com", "GET", PUBLIC_REPO + "/releases/assets/42")
            self.assertEqual(api["headers"]["Authorization"], "Bearer fixture_private_token")
            self.assertEqual(api["headers"]["Accept"], "application/octet-stream")
            cdn = self.request(-1, host, "GET", path)
            self.assertNotIn("Authorization", cdn["headers"])
            self.assertNotIn("fixture_private_token", str(cdn))

    def test_redirect_trust_boundary(self):
        for location in ("http://objects.githubusercontent.com/download", "/relative", "//objects.githubusercontent.com",
                         "https://objects.githubusercontent.com.example.invalid/download",
                         "https://github.com/download", "https://api.github.com/download",
                         "https://user@objects.githubusercontent.com/download",
                         "https://objects.githubusercontent.com:8080/download",
                         "https://objects.githubusercontent.com//download", "https://objects.githubusercontent.com/x#y",
                         "https://objects.githubusercontent.com/x\ny"):
            self.replies.append(Reply(302, Location=location))
            with self.subTest(location=location), self.assertRaises(ValueError):
                self.client.download(42, 3, 3)
        repeated = Reply(302, Location="https://objects.githubusercontent.com/asset?sig=secret")
        self.replies.extend([Reply(302, Location="https://objects.githubusercontent.com/x"), repeated])
        with self.assertRaises(ValueError) as caught:
            self.client.download(42, 3, 3)
        self.assertNotIn("secret", str(caught.exception))
        self.assertTrue(repeated.closed)

    def test_bounded_actual_length_and_deadline(self):
        large = b"a" * 70000
        reply = Reply(data=large, Transfer_Encoding="chunked")
        self.replies.append(reply)
        self.assertEqual(self.client.download(2, len(large), len(large)), large)
        self.assertLessEqual(max(reply.reads), 65536)
        for data in (b"", b"ab", b"abcd"):
            self.replies.append(Reply(data=data))
            with self.assertRaises(ValueError):
                self.client.download(42, 3, 3)
        self.replies.append(Reply(data=b"abc"))
        with patch.object(gh.time, "monotonic", side_effect=[0, 125]), self.assertRaises(ValueError):
            self.client.download(42, 3, 3)

    def test_header_rejection_precedes_body_read(self):
        duplicate = Reply(Content_Length="3")
        duplicate.headers["Content-Length"] = "3"
        for reply in (duplicate, Reply(Content_Length="2"), Reply(Content_Length="4"), Reply(Content_Length="-1"),
                      Reply(Content_Length="2000000001"), Reply(Content_Length="3", Transfer_Encoding="chunked"),
                      Reply(Content_Encoding="gzip"), Reply(206)):
            self.replies.append(reply)
            with self.assertRaises(ValueError):
                self.client.download(1, 3, 3)
            self.assertEqual(reply.reads, [])
            self.assertTrue(reply.closed)

    def test_get_404_is_distinct_from_invalid_or_denied_responses(self):
        self.replies.append(Reply(404))
        with self.assertRaises(gh.NotFound):
            self.client.api("GET", "/releases/tags/PTF001")
        for reply in (Reply(403), Reply(429), Reply(500), Reply(302), Reply(data=b"not JSON"),
                      Reply(data=b'{"id":1,"id":2}'), Reply(data=b"123"), Reply(Content_Length=str(gh.MAX_JSON+1))):
            self.replies.append(reply)
            with self.assertRaises(ValueError) as caught:
                self.client.api("GET", "/releases/tags/PTF001")
            self.assertNotIsInstance(caught.exception, gh.NotFound)
        self.replies.append(Reply(404))
        with self.assertRaises(ValueError) as caught:
            self.client.api("POST", "/releases", {})
        self.assertNotIsInstance(caught.exception, gh.NotFound)
        for exception in (OSError, HTTPException):
            self.https.side_effect = exception("fixture_private_token")
            with self.assertRaises(ValueError) as caught:
                self.client.api("GET", "/releases/84")
            self.assertNotIn("fixture_private_token", str(caught.exception))


if __name__ == "__main__":
    unittest.main()
