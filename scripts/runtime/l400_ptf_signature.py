#!/usr/bin/env python3
"""Sign or authenticate offline staging bytes. Never install, extract or apply a PTF."""
import argparse
from contextlib import contextmanager
import hashlib
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile

DOMAIN = b"Linux/400 PTF staging\x00Ed25519\x00v1\x00"
MAX_PTF_FILE = 2_000_000_000  # Decimal bytes per distribution asset.
MAX_ARCHIVE = min(MAX_PTF_FILE, 513 * 1024 * 1024)  # l400-ptf-create/src/metadata.rs
OPENSSL = "/usr/bin/openssl"
ED25519_SPKI = bytes.fromhex("302a300506032b6570032100")  # RFC 8410, 32-byte public key


@contextmanager
def regular_input(path, limit, private=False):
    fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW)
    with os.fdopen(fd, "rb") as stream:
        before = os.fstat(fd)
        if not stat.S_ISREG(before.st_mode) or before.st_nlink != 1 or not 0 < before.st_size <= limit:
            raise ValueError("Expected a bounded, regular, single-link input")
        if private and (before.st_uid != os.geteuid() or before.st_mode & 0o077):
            raise ValueError("Signing key must be private and owned by the current user")
        yield stream
        after = path.lstat()
        if (not os.path.samestat(before, after) or before.st_ctime_ns != after.st_ctime_ns
                or stream.tell() != before.st_size):
            raise ValueError("Input changed during snapshot")


def run(argv, error, key=b""):
    result = subprocess.run(argv, input=key, capture_output=True, timeout=180,
                            env={"PATH": os.defpath, "LC_ALL": "C"})
    if result.returncode:
        raise ValueError(error)
    return result.stdout


def load_key(path, signing):
    with regular_input(path, 8192, private=signing) as stream:
        key = stream.read(8193)
    label = b"PRIVATE KEY" if signing else b"PUBLIC KEY"
    if not re.fullmatch(b"-----BEGIN " + label + rb"-----\r?\n[A-Za-z0-9+/=\r\n]+-----END "
                        + label + rb"-----(?:\r?\n)?", key):
        raise ValueError("Expected exactly one unencrypted PEM key of the requested type")
    flags = [] if signing else ["-pubin"]
    public = run([OPENSSL, "pkey", *flags, "-inform", "PEM", "-pubout", "-outform", "DER"],
                 "OpenSSL rejected the key", key)
    if not public.startswith(ED25519_SPKI) or len(public) != len(ED25519_SPKI) + 32:
        raise ValueError("An Ed25519 key is required")
    return key, hashlib.sha256(public).hexdigest()


def check_policy(path, fingerprint, *, header="L400-PTF-TRUST-V1"):
    """Use only the operator's explicit policy, never discover trust in a package."""
    with regular_input(path, 16 * 1024) as stream:
        meta = os.fstat(stream.fileno())
        if meta.st_uid not in (0, os.geteuid()) or meta.st_mode & 0o022:
            raise ValueError("Trust policy must be operator-owned and protected against writes")
        raw = stream.read(16 * 1024 + 1)
    return authorize(raw, fingerprint, header=header)


def authorize(raw, fingerprint, *, header="L400-PTF-TRUST-V1"):
    """Match exactly one locally managed allow entry, never a package hint."""
    lines = raw.decode("ascii").splitlines()
    if not lines or lines[0] != header or len(lines) > 129:
        raise ValueError("Invalid or oversized trust policy")
    entries = {}
    for line in lines[1:]:
        entry = re.fullmatch(r"(allow|revoke) ([0-9a-f]{64})", line)
        if not entry or entry[2] in entries:
            raise ValueError("Malformed or duplicate trust entry")
        entries[entry[2]] = entry[1]
    if entries.get(fingerprint) != "allow":
        raise ValueError("Signing key unknown or revoked")
    return hashlib.sha256(raw).hexdigest()


def snapshot(path, archive, message):
    digest = hashlib.sha256()
    with regular_input(path, MAX_ARCHIVE) as source, archive.open("xb") as copy, message.open("xb") as data:
        data.write(DOMAIN)
        remaining = os.fstat(source.fileno()).st_size
        if remaining > MAX_ARCHIVE:
            raise ValueError("Archive exceeds the staging limit")
        while remaining:
            chunk = source.read(min(remaining, 1024 * 1024))
            if not chunk:
                raise ValueError("Truncated staging archive")
            remaining -= len(chunk)
            digest.update(chunk)
            copy.write(chunk)
            data.write(chunk)
    return digest.hexdigest()


def validate(validator, archive, digest):
    output = run([validator.absolute(), "--verify-staging", archive], "Staging integrity failed")
    summary = output.partition(b"\n")[0]
    if not (summary.startswith(b"Unsigned staging integrity PASS: ") and
            summary.endswith(f" archive_sha256={digest}; signature=UNVERIFIED application=NOT_AUTHORIZED".encode())):
        raise ValueError("Unexpected staging receipt or archive digest mismatch")


def authenticate(validator, archive, message, digest, detached, key):
    """Verify only private snapshots. Return before the caller can consume any member."""
    run([OPENSSL, "pkeyutl", "-rawin", "-inkey", "/proc/self/fd/0", "-keyform", "PEM",
         "-in", message, "-verify", "-pubin", "-sigfile", detached], "Ed25519 verification failed", key)
    validate(validator, archive, digest)


def publish(path, signature):
    parent = path.parent.lstat()
    if not stat.S_ISDIR(parent.st_mode) or parent.st_uid != os.geteuid() or parent.st_mode & 0o077:
        raise ValueError("Signature output requires a private directory owned by the current user")
    with tempfile.NamedTemporaryFile(dir=path.parent) as output:
        output.write(signature)
        output.flush()
        os.fsync(output.fileno())
        os.link(output.name, path)  # Atomic publication, never replace an existing name.


def process(args):
    signing = args.action == "sign"
    policy = ""
    with tempfile.TemporaryDirectory(prefix="l400-ptf-") as directory:
        archive, message, detached = (Path(directory) / name for name in ("archive", "message", "sig"))
        digest = snapshot(args.archive, archive, message)
        pkey = [OPENSSL, "pkeyutl", "-rawin", "-inkey", "/proc/self/fd/0", "-keyform", "PEM", "-in", message]
        if signing:
            validate(args.validator, archive, digest)
            key, fingerprint = load_key(args.private_key, True)
            signature = run([*pkey, "-sign"], "Ed25519 signing failed", key)
            if len(signature) != 64:
                raise ValueError("Invalid Ed25519 signature length")
            publish(args.signature, signature)
            state = "CREATED"
        else:
            with regular_input(args.signature, 64) as stream:
                signature = stream.read(65)
            if len(signature) != 64:
                raise ValueError("Expected a detached 64-byte Ed25519 signature")
            detached.write_bytes(signature)
            key, fingerprint = load_key(args.public_key, False)
            if args.trust_policy is not None:
                policy = " policy_sha256=" + check_policy(args.trust_policy, fingerprint)
            authenticate(args.validator, archive, message, digest, detached, key)
            state = "VERIFIED"
    print(f"PTF staging v1 signature={state} archive_sha256={digest} "
          f"public_key_sha256={fingerprint}{policy} application=NOT_AUTHORIZED")


class UniquePath(argparse.Action):
    def __call__(self, parser, namespace, values, option_string=None):
        if getattr(namespace, self.dest) is not None:
            parser.error(f"Duplicate option {option_string}")
        setattr(namespace, self.dest, values)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    commands = parser.add_subparsers(dest="action", required=True)
    for action, key in [("sign", "--private-key"), ("verify", "--public-key")]:
        command = commands.add_parser(action, allow_abbrev=False)
        command.add_argument("archive", type=Path)
        command.add_argument(key, required=True, type=Path, action=UniquePath)
        if action == "verify":
            command.add_argument("--trust-policy", type=Path, action=UniquePath,
                                 help="Also require the signing key in this local allow/revoke policy")
        command.add_argument("--signature", required=True, type=Path, action=UniquePath)
        command.add_argument("--validator", required=True, type=Path, action=UniquePath,
                             help="Trusted l400-ptf-create executable")
    try:
        process(parser.parse_args())
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        print(f"PTF staging rejected: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
