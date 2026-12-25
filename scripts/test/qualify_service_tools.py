#!/usr/bin/env python3
"""Build and inspect service program artifacts. Never activate them or contact a runtime."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

import test_workspace as workspace

ROOT = workspace.ROOT
BINDER = "service::activation::binder::"
GENERATORS = {
    "l400": (
        "compiler::service::resources::tests::prepare_resource_cli_sources",
        BINDER + "c::borrowed::tests::emit_own_borrowed_c_fixture_headers",
        BINDER + "c::resources::tests::prepare_own_resource_headers",
        BINDER + "c::tests::emit_native_fixture_headers_from_real_export_contract",
        BINDER + "cobol::borrowed::tests::generate_own_borrowed_cobol_sources",
        BINDER + "cobol::tests::generate_cobol_fixture_bindings",
        BINDER + "mixed::tests::generation::generate_mixed_fixture_sources",
        BINDER + "rpg::tests::emit_c_header",
    ),
    "srv400c": ("borrowed::tests::prepare_own_borrowed_cli_sources",),
}
TESTS = ("test_resource_service_cli", "test_borrowed_service_cli", "test_resource_languages_cli")


GENERATED_FILES = {
    "headers": 4, "mixed": 14, "borrowed-c": 4, "borrowed-cobol": 24, "cobol": 15,
    "cli": 11, "resource": 2, "resource-cli": 2,
}
LANGUAGE_SOURCES = {
    "rpg": "libl400/src/service/activation/binder/rpg/resources/program.rpgle",
    "cobol": "libl400/src/service/activation/binder/image/resources/cobol/program.cob",
}


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def executable(entries, name):
    paths = {Path(row["executable"]) for row in entries if row["target"]["name"] == name
             and row["profile"]["test"] and row.get("executable")}
    if len(paths) != 1:
        raise ValueError(f"Expected one current libtest for {name}")
    return paths.pop().resolve(strict=True)


def prepare_sources(root, executables, env):
    root.mkdir()
    # The CLI generators and resource header generator create their own directory.
    for name in ("mixed", "headers", "borrowed-c", "borrowed-cobol", "cobol"):
        (root / name).mkdir()
    env.update(L400_BORROWED_CLI_FIXTURES=str(root / "cli"),
               L400_RESOURCE_CLI_FIXTURES=str(root / "resource-cli"),
               L400_MIXED_GENERATE=str(root / "mixed"), L400_SERVICE_C_HEADER_DIR=str(root / "headers"),
               L400_BORROWED_C_HEADER_DIR=str(root / "borrowed-c"),
               L400_BORROWED_COBOL_GENERATE=str(root / "borrowed-cobol"),
               L400_SERVICE_COBOL_GENERATE=str(root / "cobol"), L400_RESOURCE_HEADERS=str(root / "resource"))
    for target, names in GENERATORS.items():
        output = subprocess.check_output([executables[target], "--ignored", "--exact", "--test-threads=1", *names],
                                         text=True, cwd=ROOT, env=env, timeout=90)
        print(output, end="")
        if sorted(line for line in output.splitlines() if line.startswith("test ") and not line.startswith("test result:")) != [
                f"test {name} ... ok" for name in sorted(names)]:
            raise ValueError(f"Incomplete source generation for {target}")


def private_frontend(directory, env):
    # Service bridges must catch an unwind before crossing the C boundary.
    # Do not reuse the aborting report SDK or change the workspace profiles.
    built = workspace.artifacts("build", "--manifest-path", "rpg_frontend/Cargo.toml", "--lib",
                                env=dict(os.environ, CARGO_PROFILE_DEV_PANIC="unwind"))
    deps = workspace.expose(directory, built)
    frontend = deps / workspace.artifact(built, "l400_rpg_frontend", ".rlib").name
    sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
    env.update(RUSTC=str(Path(sysroot) / "bin/rustc"), L400_IMAGE_FRONTEND=str(frontend),
               L400_RESOURCE_RPG_FRONTEND=str(frontend), L400_IMAGE_FRONTEND_SHA256=digest(frontend))
    return frontend


def inventory(root):
    paths = sorted(root.rglob("*"))
    if any(x.is_symlink() or not (x.is_file() or x.is_dir()) for x in paths):
        raise ValueError("Unexpected source type")
    files = {str(path.relative_to(root)): digest(path) for path in paths if path.is_file()}
    counts = {path.name: sum(name.startswith(path.name + "/") for name in files)
              for path in root.iterdir()}
    if counts != GENERATED_FILES:
        raise ValueError(f"Incomplete generated sources: {counts}")
    return files


def receipts(output, binary, sources):
    def read(name, *flags):
        path = output / f"{name}.json"
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"Missing {name} report")
        report = json.loads(path.read_bytes())
        if report["binary_sha256"] != binary or any(report[key] is not False for key in flags):
            raise ValueError(f"Unexpected {name} observations")
        return report

    package = read("resource", "installed_runtime")
    read("image", "generated_image_loaded")
    if (package["source_sha256"] != sources["resource-cli/own.c"]
            or package["config_sha256"] != sources["resource-cli/config.json"]):
        raise ValueError("Resource inputs do not match")
    borrowed = read("borrowed", "installed_runtime", "native_artifacts_executed")
    languages = ("c", "rpg", "cobol", "rust")
    if (set(borrowed["artifacts"]) != {f"{lang}/{kind}" for lang in languages for kind in ("package", "image")}
            or borrowed["source_sha256"] != {lang: sources[f"cli/{lang}.source"] for lang in languages}):
        raise ValueError("Incomplete borrowed artifacts")
    compiled = read("languages", "runtime_installed", "images_loaded", "resources_resolved")
    if (any(set(compiled[group]) != set(LANGUAGE_SOURCES) for group in ("packages", "images"))
            or compiled["source_sha256"] != {lang: digest(ROOT / path) for lang, path in LANGUAGE_SOURCES.items()}):
        raise ValueError("Incomplete RPG or COBOL artifacts")


def run_tests():
    suite = unittest.defaultTestLoader.loadTestsFromNames(TESTS)
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    if not result.wasSuccessful() or result.skipped or result.testsRun < 30:
        raise SystemExit(1)


def qualify(output, work):
    env = {k: v for k, v in os.environ.items() if not k.startswith("L400_") or k.startswith("L400_COBOL_")}
    workspace.configure_cobol(env)
    tests = workspace.artifacts("test", "--no-run", "--workspace", "--exclude", "l400-ebpf",
                                "--lib", "--bins", "--tests")
    executables = {name: executable(tests, name) for name in GENERATORS}
    service = workspace.artifact(workspace.build("-p", "l400", "--bin", "srv400c"), "srv400c")
    env.update(L400_SRV400C=str(service), L400_RESOURCE_CLI_EVIDENCE=str(output / "resource.json"),
               L400_RESOURCE_IMAGE_EVIDENCE=str(output / "image.json"),
               L400_BORROWED_CLI_EVIDENCE=str(output / "borrowed.json"),
               L400_RESOURCE_LANGUAGES_EVIDENCE=str(output / "languages.json"))
    frontend = private_frontend(work, env)
    tools = {"srv400c": service, "frontend": frontend, "rustc": Path(env["RUSTC"]),
             "cobc": Path(shutil.which(env["COBC"])), "cc": Path(shutil.which("cc")),
             **{name + "-libtest": binary for name, binary in executables.items()}}
    inputs = {name: digest(path) for name, path in tools.items()}
    fixtures = work / "fixtures"
    prepare_sources(fixtures, executables, env)
    sources = inventory(fixtures)
    subprocess.run([sys.executable, "-B", "-c", "from qualify_service_tools import run_tests; run_tests()"],
                   env=env, cwd=ROOT / "scripts/test", timeout=900, check=True)
    if inventory(fixtures) != sources or any(digest(path) != inputs[name] for name, path in tools.items()):
        raise ValueError("Service fixture or input changed")
    receipts(output, inputs["srv400c"], sources)
    with (output / "inputs.json").open("x") as f:
        json.dump(dict(sha256=inputs, sources=sources, tests=TESTS, generated_by=GENERATORS), f, indent=2)
    print(f"PASS service artifacts, {len(sources)} generated files, no activation")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence-dir", type=Path, help="New directory for the five reports")
    args = parser.parse_args()
    os.umask(0o077)
    os.chdir(ROOT)
    os.environ.setdefault("CARGO_TARGET_DIR", str(ROOT / "target"))
    with tempfile.TemporaryDirectory(prefix="l400-service-tools-") as directory:
        work = Path(directory).resolve()
        output = args.evidence_dir.resolve() if args.evidence_dir else work / "evidence"
        output.mkdir()
        qualify(output, work)


if __name__ == "__main__":
    main()
