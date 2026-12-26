#!/usr/bin/env python3
"""Test the private native SDK. No host install, production data or migration."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from qualify_service_tools import digest
import test_workspace as workspace

ROOT = workspace.ROOT
LIB = ROOT / "libl400"
VERSION = (LIB / "berkeleydb.version").read_text().strip()
ARCHIVE = f"lib/libdb-{VERSION.rsplit('.', 1)[0]}.a"
SLED = ("service::dtaq_lifetime_tests::", "service::pf_lifetime_tests::",
        "service::pf_metadata_lifetime_tests::", "service::lf_lifetime_tests::",
        "dtaq::fifo::", "dtaq::capacity::", "dtaq::byte_capacity::")
# Select actual cross-backend contracts explicitly. Other cases inspect
# raw sled trees, keyed queues, binary receipts or multiple PF members.
DIRECT = """
dtaq::tests::dtaq_round_trip_and_read_all
dtaq::tests::cancelled_receive_leaves_queued_data_untouched
dtaq::tests::waiting_receive_observes_cross_thread_cancellation_without_consuming
dtaq::tests::bounded_display_preserves_binary_fifo_and_never_consumes_on_limit
service::pf_lifetime_tests::open_and_open_member_each_retain_original_after_creator_drops
service::pf_lifetime_tests::thread_borrows_real_handle_and_owner_loss_refuses_later_work
service::pf_lifetime_tests::surviving_pf_uses_original_scope_for_real_dependent_index_updates
service::pf_lifetime_tests::foreign_active_original_cannot_adopt_an_escaped_handle
service::pf_metadata_lifetime_tests::bound_cache_cannot_be_modified_by_absent_or_foreign_scope
service::pf_metadata_lifetime_tests::revocation_after_first_real_schema_write_returns_error_and_preserves_partial_state
service::lf_lifetime_tests::transferred_lf_observes_original_owner_closure_before_later_io
service::lf_lifetime_tests::pf_change_keeps_derived_indexes_consistent_without_granting_public_lf_change
service::lf_lifetime_tests::changed_source_backend_metadata_is_not_reinterpreted_or_repaired
service::lf_lifetime_tests::public_lf_metadata_cannot_redirect_real_origin_or_filter_lookup
service::dtaq_lifetime_tests::failed_constructor_after_registration_keeps_original_until_explicit_close
service::dtaq_lifetime_tests::queue_cannot_redirect_via_public_backend_or_persisted_type
service::dtaq_lifetime_tests::real_wait_observes_original_closure_in_another_thread
service::dtaq_lifetime_tests::scoped_reopen_shares_health_and_refuses_standalone_adoption_both_directions
""".split()


def verify(sdk):
    lines = []
    for name in ("include/db.h", ARCHIVE, "LICENSE"):
        path = sdk / name
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"Expected private SDK file {path}")
        lines.append(f"{digest(path)}  {name}")
    if (sdk / "SHA256SUMS").read_text().splitlines() != lines:
        raise ValueError("Unexpected SDK files or digests")
    return lines


def legacy(sdk, include, library):
    source = ROOT / "scripts/test/fixtures/bdb_roundtrip.c"
    cc = [os.environ.get("CC", "cc"), "-std=gnu17", "-O2", "-Wall", "-Werror"]
    flags = [f"-DL400_DB_{k}={v}" for k, v in zip(("MAJOR", "MINOR", "PATCH"),
                                                VERSION.split("."), strict=True)]
    with tempfile.TemporaryDirectory() as name:
        work = Path(name)
        old, new = work / "old", work / "new"
        original, copy = work / "original.db", work / "copy.db"
        subprocess.run([*cc, "-I", include, source, library, "-o", old], check=True)
        modern = ["-DMODERN", *flags, "-I", LIB / "src", "-I", sdk / "include", source]
        bad = subprocess.run([*cc, "-I", include, *modern, "-fsyntax-only"], capture_output=True)
        if not bad.returncode or b"header does not match" not in bad.stderr:
            raise ValueError("Mismatched Berkeley DB header was not explicitly rejected")
        subprocess.run([*cc, *modern, sdk / ARCHIVE, "-lpthread", "-ldl", "-o", new], check=True)
        subprocess.run([old, "write", original], check=True)
        before = digest(original)
        shutil.copyfile(original, copy)
        subprocess.run([new, "edit", copy], check=True)
        subprocess.run([old, "check", copy], check=True)
        if before != digest(original) or digest(copy) == before:
            raise ValueError("Expected changes to the private copy only")
        print("Verified 100 synthetic Btree records in both versions. Original unchanged.")


def check(binary, backend, cases):
    env = dict(os.environ, L400_STORAGE_BACKEND=backend)
    proc = subprocess.run([binary, "--exact", "--test-threads=1", *sorted(cases)],
                          env=env, cwd=LIB, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                          timeout=300, text=True)
    if proc.returncode or f"test result: ok. {len(cases)} passed; 0 failed; 0 ignored;" not in proc.stdout:
        raise RuntimeError(proc.stdout)
    print(f"{backend} passed {len(cases)} cases", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--legacy-include", type=Path)
    parser.add_argument("--legacy-library", type=Path)
    args = parser.parse_args()
    if bool(args.legacy_include) != bool(args.legacy_library):
        parser.error("Supply both historical 5.3.28 inputs or neither")
    sdk = Path(os.getenv("L400_BDB_ROOT", ROOT / f"target/berkeleydb-{VERSION}")).resolve(strict=True)
    inputs = verify(sdk)
    if args.legacy_include:
        legacy(sdk, args.legacy_include.resolve(strict=True), args.legacy_library.resolve(strict=True))
    artifacts = workspace.artifacts("test", "--offline", "-p", "l400", "--features", "berkeleydb",
                                    "--lib", "--no-run", env=dict(os.environ, L400_BDB_ROOT=str(sdk)))
    binary = workspace.libtest(artifacts, "l400")
    if b"libdb-" in subprocess.check_output(["readelf", "-d", binary]):
        raise ValueError("Unexpected dynamically loaded Berkeley DB")
    listing = subprocess.check_output([binary, "--list"], cwd=LIB, text=True)
    tests = {s.removesuffix(": test") for s in listing.splitlines() if s.endswith(": test")}
    native = {s for s in tests if s.startswith("bdb_native::")}
    files = {s for s in tests if s.startswith("db::tests::")} - {"db::tests::test_zfs_e2e_lf"}
    sled = {s for s in tests if s.startswith(SLED)}
    if len(native) < 8 or len(files) < 13 or len(sled) < 101 or not set(DIRECT) <= tests:
        raise ValueError("Missing adapter, public or lifetime cases")
    check(binary, "berkeleydb", native)
    check(binary, "berkeleydb", files | set(DIRECT))
    check(binary, "sled", sled)
    if verify(sdk) != inputs:
        raise ValueError("SDK changed during qualification")


if __name__ == "__main__":
    main()
