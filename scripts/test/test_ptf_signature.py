#!/usr/bin/env python3
"""Offline integration checks with real D13B and disposable OpenSSL key pairs."""
import argparse
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile

SCRIPT = Path(__file__).resolve().parents[1] / "runtime/l400_ptf_signature.py"
OPENSSL = "/usr/bin/openssl"
PREFIX = b"Linux/400 PTF staging\x00Ed25519\x00v1\x00"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--validator", required=True, type=Path)
    validator = parser.parse_args().validator.resolve(strict=True)
    checks = []

    def check(label, ok):
        if not ok:
            raise AssertionError(label)
        checks.append(label)
        print("PASS", label)

    with tempfile.TemporaryDirectory(prefix="l400-ptf-signature-") as directory:
        root = Path(directory)
        env = {"PATH": os.defpath, "LC_ALL": "C", "TMPDIR": directory}

        def run(*argv, status=0):
            result = subprocess.run(argv, cwd=root, env=env, stdin=subprocess.DEVNULL,
                                    capture_output=True, timeout=30)
            if result.returncode != status:
                raise AssertionError((argv, result.returncode, result.stderr))
            if status and result.stdout:
                raise AssertionError("Rejected command reported partial success")
            return result

        def keys(name, algorithm="ED25519"):
            private, public = root / name, root / (name + ".pub")
            run(OPENSSL, "genpkey", "-algorithm", algorithm, "-out", private)
            run(OPENSSL, "pkey", "-in", private, "-pubout", "-out", public)
            return private, public

        private, public = keys("temporary")
        _, other = keys("other")
        wrong_private, wrong_public = keys("wrong", "X25519")
        payload = root / "payload"
        payload.write_bytes(b"synthetic-only\x00\xff")
        target = root / "must-never-install"
        archive, changed_mode = root / "staging.tgz", root / "changed.tgz"
        for path, mode in [(archive, "640"), (changed_mode, "755")]:
            run(validator, "--id", "PTFTEST", "--name", "Offline review", "--target-version", "0.2.1",
                "--files", f"{payload}:{target}:{mode}", "--output", path)
        signature = root / "staging.sig"
        original = archive.read_bytes()
        digest = hashlib.sha256(original).hexdigest().encode()

        def invoke(action, path=archive, sig=signature, key=None, binary=validator, status=0, policy=None):
            args = [sys.executable, "-I", SCRIPT, action, path, "--validator", binary, "--signature", sig]
            if key is not None:
                args.extend(["--private-key" if action == "sign" else "--public-key", key])
            if policy is not None:
                args.extend(["--trust-policy", policy])
            return run(*args, status=status)

        signed = invoke("sign", key=private)
        saved = signature.read_bytes()
        check("detached signature and no application permission",
              len(saved) == 64 and b"signature=CREATED" in signed.stdout and digest in signed.stdout
              and b"application=NOT_AUTHORIZED" in signed.stdout)
        verified = invoke("verify", key=public)
        check("trusted explicit key verifies exact receipt", b"signature=VERIFIED" in verified.stdout
              and signed.stdout.partition(b"archive_sha256=")[2] == verified.stdout.partition(b"archive_sha256=")[2])
        policy = root / "trusted"
        fingerprint = verified.stdout.split(b"public_key_sha256=")[1].split()[0].decode()
        replacement = "a" * 64
        header = "L400-PTF-TRUST-V1\n"
        policy.write_text(header + f"allow {fingerprint}\nallow {replacement}\n")
        policy.chmod(0o600)
        result = invoke("verify", key=public, policy=policy)
        check("overlap during key rotation records exact policy",
              b"policy_sha256=" + hashlib.sha256(policy.read_bytes()).hexdigest().encode() in result.stdout)
        policy.chmod(0o620)
        check("writable policy rejected", b"protected" in invoke(
            "verify", key=public, policy=policy, status=1).stderr)
        policy.chmod(0o600)
        for reason, data in [
                ("unknown key", header + f"allow {replacement}"),
                ("retired key", header + f"revoke {fingerprint}\nallow {replacement}"),
                ("conflicting key", header + f"allow {fingerprint}\nrevoke {fingerprint}"),
                ("trailing entry", header + f"allow {fingerprint}\nunknown"),
                ("wrong version", f"L400-PTF-TRUST-V2\nallow {fingerprint}")]:
            policy.write_text(data)
            check(reason + " denied before content inspection", b"absent" not in invoke(
                "verify", key=public, policy=policy, binary=root / "absent", status=1).stderr)
        message = root / "message"
        message.write_bytes(PREFIX + original)
        run(OPENSSL, "pkeyutl", "-verify", "-rawin", "-pubin", "-inkey", public,
            "-in", message, "-sigfile", signature)
        check("independent OpenSSL verification of exact v1 message", archive.read_bytes() == original)
        invoke("sign", key=private, status=1)
        check("existing signature preserved", signature.read_bytes() == saved)
        invoke("verify", status=2)
        invoke("verify", key=private, status=1)
        duplicate = run(sys.executable, "-I", SCRIPT, "verify", archive, "--validator", validator,
                        "--signature", signature, "--public-key", other, "--public-key", public, status=2)
        check("ambiguous trust inputs rejected", b"Duplicate option --public-key" in duplicate.stderr)
        check("verification requires a public key", b"verification failed" in
              invoke("verify", key=other, status=1).stderr)
        check("changing only the tar mode invalidates a structurally valid archive",
              b"verification failed" in invoke("verify", changed_mode, key=public, status=1).stderr)
        candidate = root / "candidate.sig"
        for kind, contents in [("short", saved[:-1]), ("trailing", saved + b"x"),
                               ("tampered", bytes([saved[0] ^ 1]) + saved[1:])]:
            candidate.write_bytes(contents)
            rejected = invoke("verify", sig=candidate, key=public, binary=root / "absent", status=1)
            check(kind + " signature rejected before staging validator", b"absent" not in rejected.stderr)
        for kind, prefix in [("missing domain", b""), ("wrong version", PREFIX.replace(b"v1", b"v2"))]:
            message.write_bytes(prefix + original)
            run(OPENSSL, "pkeyutl", "-sign", "-rawin", "-inkey", private, "-in", message, "-out", candidate)
            check(kind + " rejected", b"verification failed" in
                  invoke("verify", sig=candidate, key=public, status=1).stderr)
        corrupt = root / "invalid.tgz"
        corrupt.write_bytes(original + b"trailing")
        output = root / "must-not-exist.sig"
        rejected = invoke("sign", corrupt, sig=output, key=root / "absent", status=1)
        check("real validator rejects before opening the private key",
              b"Staging integrity failed" in rejected.stderr and not output.exists())
        empty = invoke("sign", sig=output, key=private, binary=Path("/usr/bin/true"), status=1)
        check("successful exit without the native receipt cannot sign",
              b"Unexpected staging receipt" in empty.stderr and not output.exists())
        message.write_bytes(PREFIX + corrupt.read_bytes())
        run(OPENSSL, "pkeyutl", "-sign", "-rawin", "-inkey", private, "-in", message, "-out", candidate)
        rejected = invoke("verify", corrupt, sig=candidate, key=public, status=1)
        check("valid signature cannot waive real staging validation", b"Staging integrity failed" in rejected.stderr)
        for action, key in [("sign", wrong_private), ("verify", wrong_public)]:
            result = invoke(action, sig=output if action == "sign" else signature, key=key, status=1)
            check(action + " rejects non-Ed25519 algorithm", b"Ed25519 key is required" in result.stderr)
        link = root / "link"
        link.symlink_to(archive)
        invoke("sign", path=link, key=private, sig=output, status=1)
        private.chmod(0o644)
        invoke("sign", key=private, sig=output, status=1)
        check("unsafe inputs leave no publication or installed payload", not output.exists() and not target.exists())
        check("temporary snapshots removed", not list(root.glob("l400-ptf-*")))
    print(f"PASS {len(checks)} offline PTF signature checks")


if __name__ == "__main__":
    main()
