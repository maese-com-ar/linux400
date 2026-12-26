#!/usr/bin/env python3
"""Offline native-musl RPG release construction/component gate, without execution."""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import tempfile
import tomllib

SPEC = importlib.util.spec_from_file_location("rpg_package", Path(__file__).with_name("package_rpg_toolchain.py"))
PKG = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PKG)
TARGETS = {f"{arch}-{vendor}-linux-musl": f"/lib/ld-musl-{arch}.so.1"
           for arch in ("x86_64", "aarch64") for vendor in ("unknown", "alpine")}
RECEIPT = "L400_RPG_RELEASE_V1"
PROBE_SOURCES = {
    "free": "rpg_frontend/examples/compiler_invoice.rpgle",
    "column": "rpg_frontend/native_example/fixtures/column_control.rpgle",
}
PROFILES = {"runtime": ("cargo-core.jsonl", "l400", ".rlib"),
            "frontend": ("cargo-frontend.jsonl", "l400_rpg_frontend", ".rlib"),
            "producer": ("cargo-producer.jsonl", "rpg400c", None)}


def sha(path):
    return PKG.digest(PKG.read_regular(path))


def abi(path, target, readelf, commands):
    if target not in TARGETS:
        raise ValueError("ABI gate requires a supported native-musl target")
    data = PKG.read_regular(path, 128 * 1024**2)
    PKG.elf(data, target)
    if struct.unpack_from("<Q", data, 24)[0] == 0:
        raise ValueError("Final ELF needs a nonzero entry point")
    output = PKG.run([readelf, "--wide", "--program-headers", "--dynamic", "--version-info", path], Path(path).parent, commands)
    if len(output) > 1024**2:
        raise ValueError("ELF inspection exceeds1MiB")
    text = output.decode(errors="strict")
    if re.search(r"GLIBC_|libc\.so\.6|ld-linux|libpthread\.so\.0|librt\.so\.1|libm\.so\.6", text):
        raise ValueError("GNU/glibc ELF cannot satisfy the musl ABI gate")
    loaders = re.findall(r"Requesting program interpreter:\s*([^\]]+)\]", text)
    needed = re.findall(r"\(NEEDED\).*Shared library:\s*\[([^\]]+)\]", text)
    if len(loaders) > 1 or (loaders and loaders != [TARGETS[target]]):
        raise ValueError("Unexpected program interpreter for native-musl target")
    if ("INTERP" in text and not loaders) or (needed and not loaders):
        raise ValueError("Unknown dynamic ELF/interpreter combination")
    return {"shape": "musl-dynamic" if loaders else "static-no-interpreter", "interpreter": loaders[0] if loaders else None,
            "needed": needed, "GLIBC_references": False, "readelf_output_sha256": PKG.digest(output),
            "readelf_sha256": sha(readelf), "proof_limit": "shape alone does not prove musl; native Rustc/Cargo provenance also required"}


def preflight(target, rustc, readelf, report):
    if target not in TARGETS:
        raise ValueError("Only native x86_64/aarch64 musl releases are supported")
    rustc, readelf = Path(rustc).resolve(strict=True), Path(readelf).resolve(strict=True)
    PKG.read_regular(readelf)
    with tempfile.TemporaryDirectory(prefix="l400-rpg-release-preflight-") as temporary:
        work = Path(temporary)
        identity = PKG.rustc_identity(rustc, work, report["commands"])
        libdir = Path(PKG.run([rustc, "--print", "target-libdir", "--target", target], work, report["commands"]).decode().strip())
        report["prerequisites"] = {"rustc": identity, "target": target, "target_libdir": str(libdir),
                                   "target_stdlib_present": libdir.is_dir() and any(libdir.glob("libstd-*.rlib")),
                                   "cross_compilation_supported": False}
        if identity["host"] != target:
            raise ValueError(f"Native Rustc host {identity['host']} differs from required {target}; no GNU fallback")
        if not report["prerequisites"]["target_stdlib_present"]:
            raise ValueError("Native-musl target stdlib is unavailable")
        source = work / "probe.rs"
        source.write_text("fn main() {}\n")
        program = work / "probe"
        PKG.run([rustc, "--edition=2024", "-C", "panic=abort", "-C", "debuginfo=0", source, "-o", program], work, report["commands"])
        report["prerequisites"]["compiler_link_probe"] = abi(program, target, readelf, report["commands"])
    return identity, rustc, readelf


def artifact(messages, name, suffix):
    """Use actual Cargo events, never an environment PROFILE assertion."""
    events = [json.loads(line) for line in messages.splitlines() if line.strip()]
    if not events or events[-1].get("reason") != "build-finished" or events[-1].get("success") is not True:
        raise ValueError("Missing successful Cargo build-finished event")
    selected = [e for e in events if e.get("reason") == "compiler-artifact" and e.get("target", {}).get("name") == name
                and e.get("profile", {}).get("opt_level") == "3"]
    if len(selected) != 1:
        raise ValueError(f"Expected one Cargo artifact event: {name}")
    event = selected[0]
    profile = event.get("profile", {})
    if profile.get("opt_level") != "3" or profile.get("debug_assertions") is not False or profile.get("test") is not False:
        raise ValueError("Cargo release opt-level3/non-test/debug-assertions-off evidence required")
    paths = [p for p in event.get("filenames", []) if p.endswith(suffix)] if suffix else [event.get("executable")]
    if len(paths) != 1 or not paths[0]:
        raise ValueError("Missing unique Cargo native artifact")
    path = Path(paths[0])
    dependency = (suffix == ".rlib" and path.parent.name == "deps" and path.parent.parent.name == "release"
                  and re.fullmatch(rf"lib{re.escape(name)}-[0-9a-f]{{16}}\.rlib", path.name))
    # Cargo 1.100 partitions the build directory by package and crate hash.
    split = (suffix == ".rlib" and path.parent.name == "out" and len(path.parents) >= 5
             and path.parents[3].name == "build" and path.parents[4].name == "release"
             and re.fullmatch(r"[a-f0-9]{16}", path.parents[1].name)
             and path.name == f"lib{name}-{path.parents[1].name}.rlib")
    if (not path.is_absolute() or ".." in path.parts or
            (path.parent.name != "release" and not dependency and not split)):
        raise ValueError("Expected a release artifact from Cargo")
    return path, profile


def dependencies(messages, target, destination):
    """Snapshot the exact runtime graph, never an ambient Cargo deps directory."""
    target = target.resolve(strict=True)
    destination.mkdir()
    for event in map(json.loads, messages.splitlines()):
        if event.get("reason") != "compiler-artifact":
            continue
        if (event["target"]["name"] == "l400_rpg_frontend"
                and event["profile"]["opt_level"] != "3"):
            continue  # build.rs also uses a separate, host-only frontend
        for name in event["filenames"]:
            path = Path(name)
            if path.suffix not in (".so", ".rlib"):
                continue
            if not path.is_relative_to(target) or path.resolve(strict=True) != path:
                raise ValueError("Cargo dependency outside this build")
            PKG.relative(path.name)
            data = PKG.read_regular(path)
            output = destination / path.name
            if output.exists():
                if PKG.read_regular(output) != data:
                    raise ValueError("Conflicting Cargo dependency basename")
            else:
                PKG.new_file(output, data, 0o755 if path.suffix == ".so" else 0o644)
    return destination


def source_inputs(source):
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=source, text=True).strip()
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("Verified source commit required")
    roots = ("libl400/", "sql_session/", "l400-ebpf-common/", "rpg_frontend/", "source_tools/", "format_file/", "format_bindings/", "dspf_compiler/", "prtf_compiler/")
    files = subprocess.check_output(["git", "ls-files"], cwd=source, text=True).splitlines()
    workspace = tomllib.loads((source / "Cargo.toml").read_text())["workspace"]
    # libl400 embeds this exact layout to bind protected order review fields.
    manifests = {"Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo/config.toml",
                 "examples/order_entry/entry.dds", "dspf_tui/Cargo.toml",
                 *PROBE_SOURCES.values(),
                 *(m + "/Cargo.toml" for m in workspace["members"])}
    selected = [n for n in files if n in manifests or any(
        n in {root + "Cargo.toml", root + "Cargo.lock", root + "build.rs"}
        or n.startswith(root + "src/") or n.startswith(root + "include/") for root in roots)]
    inputs = {}
    for name in selected:
        data = PKG.read_regular(source / name)
        original = subprocess.check_output(["git", "show", f"{commit}:{name}"], cwd=source)
        if data != original:
            raise ValueError(f"Build input differs from source commit: {name}")
        inputs[name] = PKG.digest(data)
    return commit, inputs


def verify_probes(manifest, commit, inputs):
    if manifest["source_commit"] != commit:
        raise ValueError("Release package belongs to a different source commit")
    for profile, path in PROBE_SOURCES.items():
        probe = manifest["files"].get(f"probes/{profile}.rpgle")
        if path not in inputs or not probe or probe["sha256"] != inputs[path]:
            raise ValueError(f"Packaged {profile} probe differs from the versioned source")


def build(args, report):
    identity, rustc, readelf = preflight(args.target, args.rustc, args.readelf, report)
    source, cargo = Path(args.source).resolve(strict=True), Path(args.cargo).resolve(strict=True)
    destination = Path(args.destination).absolute()
    commit, inputs = source_inputs(source)
    cargo_identity = {"sha256": sha(cargo), "version": PKG.run([cargo, "--version"], source, report["commands"]).decode().strip()}
    pin = tomllib.loads((source / "rust-toolchain.toml").read_text())["toolchain"]["channel"]
    if ("release: " + pin not in identity["verbose"].splitlines()
            or not cargo_identity["version"].startswith("cargo " + pin + " ")):
        raise ValueError("Rustc and Cargo must both match the project's stable release")
    destination.mkdir()  # Never replace an earlier build or its evidence.
    environment = os.environ.copy()
    for name in ["CARGO_BUILD_TARGET", "CARGO_ENCODED_RUSTFLAGS", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"]:
        environment.pop(name, None)
    environment.update(RUSTC=str(rustc), CARGO_TARGET_DIR=str(destination / "cargo"), CARGO_INCREMENTAL="0", RUSTFLAGS="-C debuginfo=0")
    common = [str(cargo), "build", "--locked", "--offline", "--release", "--message-format=json-render-diagnostics",
              "--config", 'profile.release.panic="abort"']
    # The optimized frontend in this invocation has the runtime's exact type
    # identity. A separate frontend-only resolution can produce a different ABI.
    builds = [("runtime", ["-p", "l400", "--lib"]),
              ("producer", ["--manifest-path", "source_tools/Cargo.toml", "--lib", "--bin", "rpg400c"])]
    artifacts, logs = {}, {}
    for role, options in builds:
        log_name, name, suffix = PROFILES[role]
        log = destination / log_name
        error = destination / (log_name + ".stderr")
        argv = common + options
        with log.open("xb") as out, error.open("xb") as err:
            result = subprocess.run(argv, cwd=source, env=environment, stdin=subprocess.DEVNULL, stdout=out, stderr=err)
        report["commands"].append({"argv": argv, "exit": result.returncode, "stdout_log": str(log), "stderr_log": str(error)})
        if result.returncode:
            raise ValueError(f"Offline native-musl Cargo build failed: {role}; see {error}")
        raw = PKG.read_regular(log, 16 * 1024**2)
        for component in (["runtime", "frontend"] if role == "runtime" else ["producer"]):
            evidence, name, suffix = PROFILES[component]
            if component == "frontend":
                PKG.new_file(destination / evidence, raw)
            path, profile = artifact(raw.decode(), name, suffix)
            if not path.is_relative_to((destination / "cargo").resolve()) or path.resolve(strict=True) != path:
                raise ValueError("Cargo artifact escaped the new build target")
            artifacts[component] = {"path": str(path), "sha256": sha(path), "bytes": path.stat().st_size, "cargo_profile": profile}
            logs[evidence] = {"sha256": PKG.digest(raw), "bytes": len(raw)}
        if role == "runtime":
            deps = dependencies(raw.decode(), destination / "cargo", destination / "dependencies")
    inspector = lambda p, t: abi(p, t, readelf, report["commands"])
    producer_abi = inspector(Path(artifacts["producer"]["path"]), args.target)
    pins = {role: item["sha256"] for role, item in artifacts.items()}
    pins["rustc"] = identity["sha256"]
    PKG.new_file(destination / "pins.json", PKG.canonical(pins))
    options = argparse.Namespace(destination=destination / "package", expected=destination / "pins.json",
        producer=artifacts["producer"]["path"], frontend_rlib=artifacts["frontend"]["path"],
        runtime_rlib=artifacts["runtime"]["path"], frontend_dependencies=deps,
        runtime_dependencies=deps, rustc=str(rustc), source_commit=commit, target=args.target,
        free_source=source / PROBE_SOURCES["free"], column_source=source / PROBE_SOURCES["column"])
    # The package contract names this primary pin frontend/runtime/producer.
    package = PKG.build(options, report["commands"], inspector)
    after_commit, after_inputs = source_inputs(source)
    if (after_commit, after_inputs) != (commit, inputs):
        raise ValueError("Source changed during release construction")
    verify_probes(PKG.verify(destination / "package", args.target), commit, inputs)
    receipt = {"schema": RECEIPT, "result": "PASS", "profile": "release", "target": args.target,
        "source_commit": commit, "source_inputs": inputs, "rustc": identity, "cargo": cargo_identity, "cargo_messages": logs,
        "artifacts": artifacts, "manifest_sha256": package["manifest_sha256"], "producer_abi": producer_abi,
        "programs": package["programs"], "ELFs_executed": False}
    PKG.new_file(destination / "release-receipt.json", PKG.canonical(receipt))
    return {"receipt": str(destination / "release-receipt.json"), "package": str(destination / "package"),
            "manifest_sha256": package["manifest_sha256"], "profile": "release", "programs": package["programs"]}


def receipt_check(receipt_path, manifest):
    raw = PKG.read_regular(receipt_path, 2 * 1024**2)
    receipt = json.loads(raw)
    if (receipt.get("schema") != RECEIPT or receipt.get("result") != "PASS" or receipt.get("profile") != "release"
            or receipt.get("target") not in TARGETS or receipt.get("target") != manifest["rustc"]["host"]
            or receipt.get("ELFs_executed") is not False
            or receipt.get("source_commit") != manifest["source_commit"] or receipt.get("rustc") != manifest["rustc"]
            or receipt.get("manifest_sha256") != PKG.digest(PKG.canonical(manifest)) or not receipt.get("source_inputs")
            or not re.fullmatch(r"[0-9a-f]{64}", receipt.get("cargo", {}).get("sha256", ""))
            or not receipt.get("cargo", {}).get("version", "").startswith("cargo ")):
        raise ValueError("Matching native-musl release build receipt required")
    paths = {"producer": "bin/rpg400c", "frontend": "lib/libl400_rpg_frontend.rlib", "runtime": "lib/libl400.rlib"}
    for role, (log, name, suffix) in PROFILES.items():
        data = PKG.read_regular(Path(receipt_path).parent / log, 16 * 1024**2)
        if receipt["cargo_messages"][log] != {"sha256": PKG.digest(data), "bytes": len(data)}:
            raise ValueError("Cargo profile evidence hash differs")
        _, profile = artifact(data.decode(), name, suffix)
        item = receipt["artifacts"][role]
        payload = manifest["files"][paths[role]]
        if item["cargo_profile"] != profile or (item["sha256"], item["bytes"]) != (payload["sha256"], payload["bytes"]):
            raise ValueError("Release artifact receipt differs from package bytes/profile")
    return receipt


def gate(args, report):
    identity, rustc, readelf = preflight(args.target, args.rustc, args.readelf, report)
    root = Path(args.package).absolute()
    manifest = PKG.verify(root, args.target)
    receipt = receipt_check(Path(args.build_receipt), manifest)
    commit, inputs = source_inputs(Path(args.source).resolve(strict=True))
    if receipt["source_inputs"] != inputs:
        raise ValueError("Release package source inputs differ from current versioned production sources")
    verify_probes(manifest, commit, inputs)
    if identity != manifest["rustc"]:
        raise ValueError("Actual Rustc differs from release package")
    inspector = lambda p, t: abi(p, t, readelf, report["commands"])
    report["producer_abi"] = inspector(root / "bin/rpg400c", args.target)
    report["programs"] = PKG.check_link(root, str(rustc), report["commands"], inspect=inspector)
    return {"receipt_sha256": sha(args.build_receipt), "manifest_sha256": PKG.digest(PKG.canonical(manifest)),
            "profile": receipt["profile"], "target": args.target}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", type=Path)
    sub = parser.add_subparsers(dest="action", required=True)
    for name in ["preflight", "build", "gate"]:
        command = sub.add_parser(name)
        for option in ["rustc", "readelf", "target"]:
            command.add_argument("--" + option, required=True)
        if name == "build":
            for option in ["source", "cargo", "destination"]:
                command.add_argument("--" + option, required=True)
        if name == "gate":
            command.add_argument("--source", required=True)
            command.add_argument("--package", required=True)
            command.add_argument("--build-receipt", required=True)
    args = parser.parse_args()
    if args.report:
        if args.report.exists() or args.report.is_symlink():
            parser.error("Report must be new; old evidence is preserved")
        for name in ["destination", "package"]:
            root = getattr(args, name, None)
            if root and args.report.resolve().is_relative_to(Path(root).resolve()):
                parser.error("Report must be outside package/build output")
    report = {"action": args.action, "result": "FAIL", "scope": "RPG_ARTIFACT_COMPONENT_ONLY_NOT_FULL_RC",
              "commands": [], "ELFs_executed": False, "installed_worker_publication_CALL_F09": False,
              "configuration_catalog_activated": False, "full_RC_acceptance": False}
    try:
        if args.action == "preflight":
            preflight(args.target, args.rustc, args.readelf, report)
        elif args.action == "build":
            report.update(build(args, report))
        else:
            report.update(gate(args, report))
        report["result"] = "PASS"
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        report["error"] = str(error)
    if args.report:
        PKG.new_file(args.report, PKG.canonical(report))
    print(json.dumps(report, indent=2))
    return 0 if report["result"] == "PASS" else 1


if __name__ == "__main__":
    raise SystemExit(main())
