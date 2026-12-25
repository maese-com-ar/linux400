#!/usr/bin/env python3
"""Run the opt-in native record, SQL and service fixtures without an installed system."""
import argparse
import json
import os
import re
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from qualify_service_tools import digest
import test_workspace as workspace

ROOT = workspace.ROOT
FEATURES = (
    "native-cobol-record-tests", "native-rpg-record-program-tests",
    "native-service-mixed-tests", "native-service-resource-c-tests",
    "native-service-resource-rpg-tests", "native-service-resource-cobol-image-tests",
    "native-service-borrowed-rust-image-tests", "native-service-language-package-tests",
)
REQUIRED = (
    "c400c_package_catalog_and_real_prelinked_provider_complete_a3_e2_binding_flow",
    "exact_prelinked_rpg_package_has_a3_e2_state_errors_and_revocation",
    "exact_prelinked_cobol_package_has_owned_runtime_and_fresh_locals",
    "two_real_gnucobol_programs_share_caller_records_and_transaction",
    "two_native_cursor_record_programs_keep_null_distinct_and_share_caller_transaction",
    "pinned_cataloged_sources_produce_real_context2_module_and_fail_closed_descriptor",
    "linked_scan_edit_execute_through_review_admission_graph_and_same_caller_facade",
    "concrete_c_rpg_images_execute_production_imports_and_keep_jobs_isolated",
    "concrete_cobol_composes_real_runtime_executes_and_closes_without_installed_host",
)
# These two tests intentionally hold a quarantine lease until process exit.
# Each is executed in its own process, like all other cases. A new ignored
# fixture (including any private worker) must be reviewed separately.
RUN_ALONE = frozenset({
    "service::activation::binder::image::borrowed::cobol::tests::"
    "corrupt_native_record_quarantines_without_disposal_replay_or_implicit_tidy",
    "service::activation::binder::image::managed_tests::"
    "abandoned_cobol_state_quarantines_image_and_keeps_tidy_blocked",
})
COBOL = {
    "sql_module": (
        "actual_cob400c_module_links_its_bridge_and_uses_borrowed_context",
        "ordinary_free_and_fixed_cobol_module_builds_keep_the_existing_path",
    ),
    "job_sql_native": (
        "native_cobol_uses_actual_job_driver_and_compiled_program_refuses_missing_context",
    ),
}


def listing(binary, env, ignored=False):
    proc = subprocess.run([binary, "--list", *(["--ignored"] if ignored else [])],
                          check=True, env=env, cwd=ROOT / "libl400",
                          stdout=subprocess.PIPE, timeout=90, text=True)
    return {line.removesuffix(": test") for line in proc.stdout.splitlines() if line.endswith(": test")}


def cases(default, native, ignored):
    if not default or not default <= native:
        raise ValueError("Native test build lost default tests")
    added = native - default
    if (added & ignored) != RUN_ALONE:
        raise ValueError(f"Changed run-alone fixtures: {sorted((added & ignored) ^ RUN_ALONE)}")
    missing = set(REQUIRED) - {name.split("::")[-1] for name in added}
    if missing:
        raise ValueError(f"Missing native cases: {sorted(missing)}")
    return sorted(added)


def run(binary, case, directory, env, output):
    directory.mkdir()
    evidence = directory / "receipts"
    evidence.mkdir()
    log = directory / "test.log"
    with log.open("xb") as out:
        isolated = ["--ignored"] if case in RUN_ALONE else []
        result = subprocess.run([binary, *isolated, "--exact", case, "--test-threads=1", "--nocapture"],
                                cwd=ROOT / output, env=dict(env, L400_NATIVE_EVIDENCE_DIR=str(evidence)),
                                timeout=240, stdout=out, stderr=subprocess.STDOUT)
    data = log.read_bytes()
    if result.returncode or b"test result: ok. 1 passed; 0 failed; 0 ignored;" not in data:
        raise RuntimeError(f"{case} failed, see {log}")
    print(f"PASS {case}", flush=True)
    return {"case": case, "log": digest(log), "receipts": {
        str(p.relative_to(evidence)): digest(p) for p in sorted(evidence.rglob("*")) if p.is_file()
    }}


def run_native_cases(binary, selected, output, env, start):
    # Independent processes and receipt directories. Keep the first failing
    # transcript for each case and never retry it or issue a partial report.
    complete = []
    failed = []
    for index, case in enumerate(selected, start):
        try:
            complete.append(run(binary, case, output / f"{index:03d}", env, "libl400"))
        except (RuntimeError, subprocess.TimeoutExpired) as error:
            failed.append(case)
            print(f"FAIL {case}: {error}", file=sys.stderr, flush=True)
    if failed:
        raise RuntimeError(f"{len(failed)} native language cases failed, see {output}")
    return complete


def copy_tool(directory, source):
    # A later Cargo integration-test build may replace target/debug/<bin>
    # with the variant built with other features. Use the SDK variant for
    # every fixture and verify its bytes independently of the Cargo alias.
    path = directory / source.name
    before = digest(source)
    with source.open("rb") as original, path.open("xb") as duplicate:
        shutil.copyfileobj(original, duplicate)
    path.chmod(0o500)
    if before != digest(path) or before != digest(source):
        raise ValueError(f"Compiler changed during staging: {source.name}")
    return path


def verify_inputs(tools, hashes):
    changed = {name for name, path in tools.items()
               if not path.is_file() or digest(path) != hashes.get(name)}
    changed.update(hashes.keys() - tools.keys())
    if changed:
        raise ValueError(f"Inputs changed during qualification: {sorted(changed)}")


def prepare(stage):
    env = workspace.prepare(stage)
    directory = Path(env["L400_COBOL_LIBDIR"])
    resident = (directory / "libcob.so.4").resolve(strict=True)
    if not directory.is_absolute() or (directory / "libcob.so").resolve(strict=True) != resident:
        raise ValueError("The compile and runtime libcob libraries must match")
    compilers = stage / "compilers"
    compilers.mkdir()
    for var in ("L400_PRTF_C400C", "L400_PRTF_COB400C", "L400_PRTF_RPG400C"):
        env[var] = str(copy_tool(compilers, Path(env[var])))
    # Use the SDK that the caller explicitly selected, including for cc-rs.
    env.update(L400_SQL_TEST_RUNTIME_RLIB=env["L400_PRTF_RUNTIME_RLIB"],
               L400_SQL_TEST_RUNTIME_DEPS=str(stage / "dependencies"),
               L400_SQL_TEST_RUNTIME_LIBDIR=str(Path(env["L400_PRTF_RUNTIME_LIB"]).parent),
               L400_COB400C=env["L400_PRTF_COB400C"],
               L400_TEST_LIBCOB_SHA256=digest(resident),
               C_INCLUDE_PATH=env["L400_COBOL_INCLUDEDIR"], LIBRARY_PATH=str(directory))
    return env, resident


def package_entries(folder, manifest, language):
    label = "L400_SERVICE_PACKAGE" if language == "c" else f"L400_SERVICE_{language.upper()}_PACKAGE"
    paths = {}
    for key in ("package", "module"):
        file = Path(manifest[key])
        if (file.parent != folder or file.is_symlink() or not file.is_file()
                or file.stat().st_nlink != 1 or digest(file) != manifest[key + "_sha256"]):
            raise ValueError(f"Unexpected {language} {key}")
        paths[key] = str(file)
    return {label + "_OBJECT": paths["module"], label + "_MODULE_SHA256": manifest["module_sha256"],
            label + "_PATH": paths["package"]}


def package_fixtures(stage, env, frontend, service):
    def build(name, *arguments):
        dest = stage / name
        subprocess.run([sys.executable, "-I", "-B", ROOT / "scripts/test" / f"prepare_{name}.py",
                        "--directory", dest, "--target-env", "gnu", *arguments],
                       env=env, check=True, cwd=ROOT, stdout=subprocess.DEVNULL, timeout=240)
        return dest, json.loads((dest / "manifest.json").read_bytes())

    env["L400_SERVICE_C400C"] = env["L400_PRTF_C400C"]
    dest, c = build("service_package_fixture", "--c400c", env["L400_SERVICE_C400C"])
    env.update(package_entries(dest, c, "c"))
    dest, others = build("language_service_fixtures", "--cob400c", env["L400_COB400C"],
                         "--rpg400c", env["L400_PRTF_RPG400C"], "--srv400c", service,
                         "--rustc", env["RUSTC"], "--frontend-rlib", frontend)
    for language in ("cobol", "rpg"):
        env.update(package_entries(dest, others[language], language))
    rpg = others["rpg"]["recipe"]["rpg"]
    if rpg["frontend_sha256"] != digest(frontend):
        raise ValueError("The linked RPG package uses a different frontend")
    env["L400_SERVICE_RPG_NATIVE_PREFIX"] = rpg["native_prefix"]
    env["L400_SERVICE_LANGUAGE_FIXTURES"] = str(dest)
    return {name: Path(path) for name, path in env.items()
            if name.startswith("L400_SERVICE_") and name.endswith(("_OBJECT", "_PATH"))}


def compiler_profiles(output, env):
    log = output / "profiles.log"
    with log.open("xb") as out:
        proc = subprocess.run([sys.executable, "-I", "-B", "test_service_language_modes.py", "-v"],
                              cwd=ROOT / "scripts/test", stdout=out, stderr=subprocess.STDOUT,
                              env=env, timeout=240)
    data = log.read_bytes()
    if (proc.returncode or not re.search(rb"\nRan 6 tests in [0-9.]+s\s+OK\s*\Z", data)
            or data.count(b" ... ok\n") != 6):
        raise RuntimeError(f"Service compiler modes incomplete, see {log}")
    print("PASS 6 native compiler profiles", flush=True)
    return digest(log)


def test_runtime(build, sdk):
    # Cargo can also build the binaries with profile.dev for an integration
    # test. The dev rlib can be a hard link or a copy under a different name.
    direct = digest(sdk)
    choices = {Path(filename) for row in build if row["target"]["name"] == "l400"
               and not row["profile"]["test"] for filename in row["filenames"]
               if filename.endswith(".rlib") and digest(Path(filename)) != direct}
    if len(choices) != 1:
        raise ValueError("Expected one test runtime distinct from the development archive")
    return choices.pop()


def test_frontend(stage, build, env):
    # The service uses Rust ABI. Select a frontend from the test graph, not
    # the aborting dev archive, and have rustc prove its types are identical.
    sdk = stage / "test"
    sdk.mkdir()
    deps = workspace.expose(sdk, build)
    runtime = deps / test_runtime(build, Path(env["L400_PRTF_RUNTIME_RLIB"])).name
    frontend = workspace.matching_frontend(deps, runtime, env["RUSTC"])
    env.update(L400_IMAGE_FRONTEND=str(frontend), L400_RESOURCE_RPG_FRONTEND=str(frontend),
               L400_IMAGE_FRONTEND_SHA256=digest(frontend),
               L400_RESOURCE_RPG_FRONTEND_SHA256=digest(frontend))
    return frontend


def qualify(stage, output):
    env, resident = prepare(stage)
    service = workspace.artifact(workspace.build("-p", "l400", "--bin", "srv400c"), "srv400c")
    service = copy_tool(stage / "compilers", service)
    tools = {"libcob": resident, "cob400c": Path(env["L400_COB400C"]),
             "srv400c": service, "c400c": Path(env["L400_PRTF_C400C"]),
             "rpg400c": Path(env["L400_PRTF_RPG400C"]),
             "rustc": Path(env["RUSTC"]), "cobc": Path(shutil.which(env["COBC"])),
             "cc": Path(shutil.which("cc")), "libl400": Path(env["L400_PRTF_RUNTIME_LIB"]),
             "sdk": Path(env["L400_PRTF_RUNTIME_RLIB"])}
    hashes = {name: digest(path) for name, path in tools.items()}
    if hashes["libcob"] != env["L400_TEST_LIBCOB_SHA256"]:
        raise ValueError("GnuCOBOL changed during preparation")
    results = []
    sql = workspace.artifacts("test", "-p", "cob400c", "--features", "native-sql-tests",
                              "--no-run", "--test", "sql_module", "--test", "job_sql_native", env=env)
    for name, probes in COBOL.items():
        executable = workspace.libtest(sql, name)
        tools[name] = executable
        hashes[name] = digest(executable)
        for probe in probes:
            results.append(run(executable, probe, output / f"{len(results):03d}", env, "cob400_compiler"))
    base = ("test", "-p", "l400", "--lib", "--no-run")
    graph = workspace.artifacts(*base, "--test", "command_contract", env=env)
    default = workspace.libtest(graph, "l400")
    tests = listing(default, env)
    frontend = test_frontend(stage, graph, env)
    tools["frontend"] = frontend
    hashes.update(default=digest(default), frontend=digest(frontend))
    packages = package_fixtures(stage, env, frontend, service)
    modes = compiler_profiles(output, env)
    tools.update(packages)
    hashes.update({name: digest(path) for name, path in packages.items()})
    built = workspace.artifacts(*base, "--features", ",".join(FEATURES), env=env)
    native = workspace.libtest(built, "l400")
    tools.update(default=default, native=native)
    hashes["native"] = digest(native)
    selected = cases(tests, listing(native, env), listing(native, env, ignored=True))
    results.extend(run_native_cases(native, selected, output, env, len(results)))
    verify_inputs(tools, hashes)
    report = {"features": list(FEATURES), "inputs": hashes, "tests": results, "profiles_log": modes}
    (output / "report.json").write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
    print(f"PASS {len(results)} native language tests")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence-dir", type=Path, required=True)
    args = parser.parse_args()
    os.umask(0o077)
    os.chdir(ROOT)
    os.environ.setdefault("CARGO_TARGET_DIR", str(ROOT / "target"))
    for key in list(os.environ):
        if key.startswith("L400_") and not key.startswith("L400_COBOL_"):
            del os.environ[key]
    # Keep the Cargo build scripts on the same compiler and C search paths
    # for the dev SDK, the SQL integration tests and both libtest builds.
    config = os.environ.copy()
    workspace.configure_cobol(config)
    sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
    os.environ.update(C_INCLUDE_PATH=config["L400_COBOL_INCLUDEDIR"],
                      LIBRARY_PATH=config["L400_COBOL_LIBDIR"],
                      RUSTC=str(Path(sysroot) / "bin/rustc"))
    output = args.evidence_dir.absolute()
    output.mkdir()
    with tempfile.TemporaryDirectory(prefix="l400-languages-") as directory:
        qualify(Path(directory).resolve(), output)


if __name__ == "__main__":
    main()
