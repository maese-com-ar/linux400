#!/usr/bin/env python3
"""Prepare the exact reviewed media for offline signing or verify a detached release signature."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile

import media_inventory as inventory
from media_inventory import digest, require

if not hasattr(__loader__, "archive"):
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "runtime"))
import l400_ptf_signature as signing

DOMAIN = b"Linux/400 distribution Ed25519 v1\n"
TRUST = "L400-RELEASE-TRUST-V1"
PROFILES = ("degraded", "full")
GUIDES = ("OPERATIONS.md", "CONSOLE.md", "BACKUP_RESTORE.md", "PTF_FORMAT.md",
          "ordapp-search-view.md", "plan/requirements.md", "HANDOVER.md")
STATION = ("scripts/build/build_ptf_server.py", "scripts/runtime/l400_ptf_signature.py",
           "scripts/runtime/l400_ptf_payload.py", "scripts/runtime/l400_system_image.py",
           "l400-ptf-server/l400_transfer.py", "l400-ptf-server/l400_ptf_service.py",
           "l400-ptf-server/l400_ptf_github.py", "l400-ptf-server/l400_github_http.py",
           "l400-ptf-server/l400_savsys_transfer.py")
DIRECTORIES = ("examples/order_close", "examples/order_entry")
CORE = (*STATION, "examples/order_close/close.cob", "examples/order_entry/amount.rpgle",
        "examples/order_entry/entry.dds", "examples/order_entry/finish.clp", "examples/order_entry/put.c")
HANDOVER = "manuals-and-ordapp.tar"
NOTES = "release-notes.md"
STATEMENT = "RELEASE"
MAX_TEXT = 1024 * 1024


def read(path, limit=MAX_TEXT):
    with signing.regular_input(path, limit) as stream:
        return stream.read(limit + 1)


def unique(pairs):
    require(len(dict(pairs)) == len(pairs), "Duplicate JSON field")
    return dict(pairs)


def validate_identity(candidate, checks, pending, review_hash):
    require(set(candidate) == {"source_commit", "version", "media_sha256"}
            and re.fullmatch("[0-9a-f]{40}", candidate["source_commit"])
            and re.fullmatch("[A-Za-z0-9][A-Za-z0-9._+-]{0,127}", candidate["version"]),
            "Unexpected candidate identity")
    hashes = candidate["media_sha256"]
    require(set(hashes) == set(checks) == set(PROFILES) and hashes["full"] != hashes["degraded"]
            and all(re.fullmatch(inventory.SHA256, item) for item in [*hashes.values(), *checks.values(), review_hash]),
            "Expected two distinct reviewed media and their exact manifests")
    require(isinstance(pending, list) and len(pending) == len(set(pending)) <= 128
            and all(re.fullmatch(r"(?:full/|degraded/)?[A-Za-z0-9-]{1,64}", item) for item in pending),
            "Unexpected pending checks")


def manual_layout(entries):
    # Earlier releases stored the same guides under docs. An archive must
    # use one complete layout, including its architecture directory.
    roots = {name.partition("/")[0] for name in entries} & {"wiki", "docs"}
    require(len(roots) == 1, "Missing or mixed manual roots")
    base = roots.pop()
    return tuple(f"{base}/{name}" for name in GUIDES), f"{base}/architecture"


def manuals(root, commit):
    # Only the named files from the actual commit. No working copy, guest disks, logs or keys.
    git = ["git", "--no-replace-objects", "-c", "tar.umask=0022", "-C", inventory.ROOT]
    roots = subprocess.check_output([*git, "ls-tree", "--name-only", commit, "--", "wiki", "docs"],
                                    text=True, timeout=30)
    guides, architecture = manual_layout(roots.splitlines())
    destination = root / HANDOVER
    with destination.open("xb") as output:
        subprocess.run([*git, "archive", "--format=tar", commit, "--",
                        *guides, *STATION, *DIRECTORIES, architecture],
                       stdout=output, timeout=120, check=True)


def inspect_manuals(path, commit):
    require(path.is_file() and not path.is_symlink() and path.stat().st_size <= 32 * MAX_TEXT,
            "Missing or oversized handover")
    with tarfile.open(path, mode="r:") as archive:
        require(archive.pax_headers.get("comment") == commit, "Manuals and application revision mismatch")
        seen, files = set(), set()
        for member in archive:
            require(re.fullmatch(r"(?:[A-Za-z0-9_-]+/)*[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*", member.name)
                    and member.name not in seen and (member.isdir() or member.isreg())
                    and not member.mode & 0o7000, "Unsafe or duplicate handover entry")
            seen.add(member.name)
            if member.isreg():
                files.add(member.name)
        guides, architecture = manual_layout(seen)
        prefixes = tuple(name + "/" for name in (*DIRECTORIES, architecture))
        require(all(name in (*guides, *STATION) or name.startswith(prefixes) for name in files),
                "Unexpected handover file")
        require(set((*guides, *CORE)) <= files, "Incomplete manuals, transfer tools or ORDAPP")
    return digest(path)


def check_profile(root, profile, candidate, manifest_hash, pending):
    folder = root / profile
    require(folder.is_dir() and not folder.is_symlink()
            and {p.name for p in folder.iterdir()} == {"SHA256SUMS", "artifacts"},
            "Unexpected profile layout")
    pin = candidate["media_sha256"][profile]
    name, files, checksum = inventory.read_archive(folder, expected_digest=pin)
    require(checksum == manifest_hash, "Archive differs from candidate review")
    data = json.loads(read(folder / "artifacts/components.json", 16 * MAX_TEXT), object_pairs_hook=unique)
    report = inventory.review(data, profile, candidate["version"], candidate["source_commit"], pin)
    alpine = data["alpine"]
    require(set(files) == {name, "BOOTX64.EFI", "vmlinuz", "components.json",
                           "initramfs-" + alpine["kernel"] + "-l400.img"}, "Unexpected boot files")
    require(not report["tools_to_review"] and data["sdk_manifest_sha256"] is not None,
            "Incomplete or outdated media tools or SDK")
    require(bool(report["licenses_to_review"]) == (profile + "/F13-licenses" in pending),
            "License status differs from the review")
    return (data["runtime_version"], data["rustc"], data["cargo"], data["host_tools"],
            data["rpg_manifest_sha256"], data["sdk_manifest_sha256"], alpine["image"], alpine["indexes_sha256"])


def checked_notes(path, review_sha256):
    notes = read(path)
    text = notes.decode("utf-8")
    require(text.strip() and "\0" not in text, "Empty or invalid release notes")
    # Handwritten notes remain supported. A draft that names a review must
    # match the actual JSON, including the current pending controls.
    pins = [line.strip() for line in text.splitlines() if "L400-REVIEW-SHA256" in line]
    require(not pins or pins == [f"`L400-REVIEW-SHA256 {review_sha256}`"],
            "Operator notes name a different or ambiguous candidate review")
    return notes


def statement(root, candidate, manifests, pending, review_sha256):
    validate_identity(candidate, manifests, pending, review_sha256)
    inputs = [check_profile(root, profile, candidate, manifests[profile], pending) for profile in PROFILES]
    require(inputs[0] == inputs[1], "Inconsistent source, runtime, SDK or build inputs")
    notes = checked_notes(root / NOTES, review_sha256)
    handover = inspect_manuals(root / HANDOVER, candidate["source_commit"])
    data = dict(candidate=candidate, manifest_sha256=manifests, manuals_sha256=handover,
                notes_sha256=hashlib.sha256(notes).hexdigest(), review_sha256=review_sha256,
                pending=sorted(pending))
    return DOMAIN + (json.dumps(data, sort_keys=True, indent=2) + "\n").encode()


def prepare(args):
    report = read(args.review, 8 * MAX_TEXT)
    review = json.loads(report, object_pairs_hook=unique)
    candidate = review["candidate"]
    if "N07" not in review["pending"]:
        workday = review["workday"]
        require(workday["eligible_for_independent_review"] is True and workday["review"] == []
                and re.fullmatch(inventory.SHA256, workday["record_sha256"])
                and workday["evidence"]["checked"] == 32
                and 0 < workday["evidence"]["distinct"] <= 32,
                "Independent workday evidence was not checked")
    manifests = {p: review["profiles"][p]["components"]["archive_manifest_sha256"] for p in PROFILES}
    review_hash = hashlib.sha256(report).hexdigest()
    validate_identity(candidate, manifests, review["pending"], review_hash)
    notes = checked_notes(args.notes, review_hash)
    root = args.directory
    root.mkdir(mode=0o700)  # Never merge, even on a retry. RELEASE appears last.
    for profile in PROFILES:
        source = getattr(args, profile)
        require(source.is_dir() and not source.is_symlink(), "Expected original RC evidence")
        _, entries, checksum = inventory.read_archive(source, expected_digest=candidate["media_sha256"][profile])
        require(checksum == manifests[profile], "Input differs from reviewed files")
        target = root / profile
        (target / "artifacts").mkdir(parents=True)
        (target / "SHA256SUMS").write_bytes(read(source / "SHA256SUMS", 16384))
        for name in entries:
            with signing.regular_input(source / "artifacts" / name, 32 * 1024**3) as stream:
                with (target / "artifacts" / name).open("xb") as output:
                    shutil.copyfileobj(stream, output, 1024 * 1024)
    (root / NOTES).write_bytes(notes)
    manuals(root, candidate["source_commit"])
    message = statement(root, candidate, manifests, review["pending"], review_hash)
    signing.publish(root / STATEMENT, message)
    return dict(signature="UNSIGNED", statement_sha256=hashlib.sha256(message).hexdigest(),
                candidate=candidate, pending=review["pending"])


def verify(args):
    root = args.directory
    require(root.is_dir() and not root.is_symlink() and {p.name for p in root.iterdir()}
            == {*PROFILES, STATEMENT, HANDOVER, NOTES}, "Unexpected distribution layout")
    message = read(root / STATEMENT, 65536)
    require(message.startswith(DOMAIN) and hashlib.sha256(message).hexdigest() == args.statement_sha256,
            "Unexpected release statement")
    for path in (args.public_key, args.trust_policy, args.signature):
        require(not path.resolve(strict=True).is_relative_to(root.resolve()), "Use independent verification inputs")
    key, fingerprint = signing.load_key(args.public_key, False)
    policy = signing.check_policy(args.trust_policy, fingerprint, header=TRUST)
    signature = read(args.signature, 64)
    require(len(signature) == 64, "Invalid Ed25519 signature length")
    with tempfile.TemporaryDirectory(prefix="l400-release-") as temp:
        data, detached = Path(temp) / "statement", Path(temp) / "signature"
        data.write_bytes(message)
        detached.write_bytes(signature)
        signing.run([signing.OPENSSL, "pkeyutl", "-rawin", "-inkey", "/proc/self/fd/0", "-keyform", "PEM",
                     "-in", data, "-verify", "-pubin", "-sigfile", detached], "Release signature rejected", key)
    record = json.loads(message[len(DOMAIN):], object_pairs_hook=unique)
    require(statement(root, record["candidate"], record["manifest_sha256"],
                      record["pending"], record["review_sha256"]) == message,
            "Release statement does not describe the actual handover")
    return dict(signature="VERIFIED", statement_sha256=args.statement_sha256, candidate=record["candidate"],
                pending=record["pending"], public_key_sha256=fingerprint, policy_sha256=policy)


def verifier(destination):
    """Create a deterministic verifier for delivery via a separate trusted channel."""
    files = [Path(module.__file__) for module in (inventory, inventory.media_tools, signing)]
    files.append(Path(__file__))
    entry = b"import release_attestation\nrelease_attestation.main(verify_only=True)\n"
    with destination.open("xb") as output, zipfile.ZipFile(output, mode="w") as bundle:
        bundle.writestr(zipfile.ZipInfo("__main__.py"), entry)
        bundle.writestr(zipfile.ZipInfo("recovery.json"),
                        json.dumps(inventory.approved_recovery(), sort_keys=True))
        for path in files:
            bundle.writestr(zipfile.ZipInfo(path.name), path.read_bytes())
    return dict(verifier_sha256=digest(destination))


def main(*, verify_only=False):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    commands = parser.add_subparsers(dest="action", required=True)
    options = {"verify": ("public-key", "trust-policy", "signature", "statement-sha256")}
    if not verify_only:
        options["prepare"] = (*PROFILES, "review", "notes")
        commands.add_parser("verifier", allow_abbrev=False).add_argument("output", type=Path)
    for action, fields in options.items():
        command = commands.add_parser(action, allow_abbrev=False)
        command.add_argument("directory", type=Path)
        for option in fields:
            command.add_argument("--" + option, action=signing.UniquePath, required=True,
                                 type=str if option == "statement-sha256" else Path)
    args = parser.parse_args()
    os.umask(0o077)
    try:
        if args.action == "verifier":
            result = verifier(args.output)
        else:
            result = prepare(args) if args.action == "prepare" else verify(args)
    except (KeyError, TypeError, ValueError, OSError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.error(f"Release handover rejected ({type(error).__name__}): {error}")
    print(json.dumps(dict(**result, publication="NOT_AUTHORIZED"), indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
