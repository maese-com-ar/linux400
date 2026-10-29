#!/usr/bin/env python3
"""Offline fixture/ABI/template audit. Does not compile Rust or execute modules."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess


ROOT = Path(__file__).resolve().parents[2]
BASE = "737bbdc8020b17c60a9e330224425558c6c4988b"
CODEC = "rpg_frontend/src/cobol_records/codec.rs"
RUNTIME = "rpg_frontend/src/cobol_records/runtime.rs"
GENERATOR = "rpg_frontend/src/cobol_records/generate.rs"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def context_declarations(source):
    result = []
    for name in ["Context", "Context2"]:
        match = re.search(r"#\[repr\(C\)\]\s*pub struct " + name + r" \{.*?\n\}",
                          source, re.S)
        require(match is not None, f"Missing {name} C representation declaration")
        result.append(match.group())
    return "\n".join(result)


def fixture(name):
    base = ROOT / "cob400_compiler/tests/record_programs" / name
    source = base.with_suffix(".cob").read_text()
    config = json.loads(base.with_suffix(".json").read_text())
    flat = " ".join(source.upper().split())
    entry = re.search(r"PROGRAM-ID\. ([A-Z0-9]+) IS INITIAL PROGRAM\.", flat)
    require(entry is not None, f"{name}: explicit INITIAL entry required")
    expected = (f'SELECT {config["file"]} ASSIGN TO "{config["file"]}" '
                f'ORGANIZATION IS INDEXED ACCESS MODE IS {config["access"]} '
                f'RECORD KEY IS {config["key"]} FILE STATUS IS {config["status"]}.')
    require(expected in flat, f"{name}: SELECT/config mismatch")
    fields = []
    for line in config["definition"].splitlines():
        match = re.fullmatch(r"\s*A\s+([A-Z][A-Z0-9-]*)\s+(\d+)([AS])\s+(.*?)\s*", line)
        if not match:
            require(re.fullmatch(r"\s*A\s+R\s+" + re.escape(config["format"]), line)
                    is not None, f"{name}: unsupported DDS fixture line")
            continue
        field, length, kind, tail = match.groups()
        length = int(length)
        scale = int(tail.split()[0]) if kind == "S" else 0
        require(kind == "A" or length > scale, f"{name}: invalid decimal fixture")
        pic = (f"X({length})" if kind == "A" else
               f"S9({length - scale})" + (f"V9({scale})" if scale else "")
               + " SIGN TRAILING SEPARATE")
        fields.append((field, pic, length + (kind == "S")))
    require(fields and len({x[0] for x in fields}) == len(fields),
            f"{name}: nonempty unique fields required")
    fd = flat.split("FILE SECTION.", 1)[1].split("WORKING-STORAGE SECTION.", 1)[0].strip()
    expected_fd = (f'FD {config["file"]}. 01 {config["record"]}. '
                   + " ".join(f"05 {field} PIC {pic}." for field, pic, _ in fields))
    require(fd == expected_fd, f"{name}: FD/DDS order or PIC mismatch")
    names = {field for field, _, _ in fields}
    require(config["key"] in names and config["key"] not in config["nulls"],
            f"{name}: declared nonnullable RECORD KEY required")
    require(f'01 {config["status"]} PIC XX.' in flat,
            f"{name}: missing two-byte status")
    for field, indicator in config["nulls"].items():
        require(field in names and
                f"01 {indicator} PIC S9(4) SIGN TRAILING SEPARATE." in flat,
                f"{name}: NULL indicator/config mismatch")
    return {"name": name, "entry": entry.group(1),
            "abi": 2 if config["version"] == "COBRECSQL1" else 1,
            "record_length": sum(x[2] for x in fields),
            "flags_length": max(1, len(config["nulls"])) * 5,
            "source_sha256": digest(source.encode()),
            "config_sha256": digest(base.with_suffix(".json").read_bytes())}


def check_c_templates(fixtures, report):
    cc = shutil.which("cc")
    require(cc is not None, "Existing cc required; no installation attempted")
    source = (ROOT / GENERATOR).read_text()
    templates = re.findall(r'r#"(.*?)"#', source, re.S)
    require(len(templates) == 2, "Review changed C generator templates before auditing")
    sql_template, main_template = templates
    values = {"contract": "17,34", "sql_field": "", "sql_gate": "", "sql_bridge": ""}
    for f in fixtures:
        selected = dict(values, entry=f["entry"], version=f["abi"],
                        len=f["record_length"], flags=f["flags_length"])
        if f["abi"] == 2:
            selected.update(
                sql_field="uint32_t (*sql)(void*,uint32_t,unsigned char*,uint32_t);",
                sql_gate=" || !c->sql",
                sql_bridge=sql_template.format(prefix="sq" + f["entry"].lower(),
                                               count=3, len=64))
        materialized = main_template.format(**selected)
        command = [cc, "-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic",
                   "-fsyntax-only", "-x", "c", "-"]
        result = subprocess.run(command, input=materialized, text=True,
                                capture_output=True, timeout=15)
        report["c_template_checks"].append({"fixture": f["name"], "argv": command,
                                            "exit": result.returncode,
                                            "stderr": result.stderr,
                                            "materialized_sha256": digest(materialized.encode())})
        require(result.returncode == 0, f'{f["name"]}: C template syntax failed')
    report["cc"] = cc
    report["c_template_inputs"] = (
        "Actual Rust raw C templates, fixture entry/ABI/FD/flags lengths; synthetic "
        "contract bytes and SQL count/span. Rust generator and module execution NOT run.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base", default=BASE)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    require(not args.evidence.exists(), "Preserve existing evidence; choose a new file")
    report = {"result": "FAIL", "scope": "STATIC_ONLY",
              "rust_compiled": False, "rust_tests_executed": False,
              "modules_produced": False, "modules_executed": False,
              "network_used": False, "fixtures": [], "c_template_checks": []}
    try:
        report["candidate"] = subprocess.check_output(
            ["git", "-C", str(ROOT), "rev-parse", "HEAD"], text=True).strip()
        report["base"] = args.base
        for name in ["scanrec", "editrec", "scansql", "editsql"]:
            report["fixtures"].append(fixture(name))
        baseline = subprocess.check_output(
            ["git", "-C", str(ROOT), "show", f"{args.base}:{RUNTIME}"], text=True)
        runtime = (ROOT / RUNTIME).read_text()
        declarations = context_declarations(runtime)
        require(declarations == context_declarations(baseline), "Context ABI1/2 declarations changed")
        baseline_generator = subprocess.check_output(
            ["git", "-C", str(ROOT), "show", f"{args.base}:{GENERATOR}"])
        require((ROOT / GENERATOR).read_bytes() == baseline_generator,
                "C bridge differs from the base; review ABI/gates before auditing")
        report["context_declarations_sha256"] = digest(declarations.encode())
        report["bridge_unchanged_from_base"] = True
        check_c_templates(report["fixtures"], report)
        report["reviewed_source_sha256"] = {
            name: digest((ROOT / name).read_bytes())
            for name in [CODEC, RUNTIME, GENERATOR, "rpg_frontend/src/cobol_records/tests.rs"]}
        report["result"] = "STATIC_CHECKS_OK"
    except Exception as error:
        report["error"] = str(error)
        raise
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        with args.evidence.open("x") as stream:
            json.dump(report, stream, indent=2)
            stream.write("\n")
    print(f'STATIC_CHECKS_OK: {len(report["fixtures"])} fixture pairs, unchanged C ABI '
          f'declarations/bridge, {len(report["c_template_checks"])} C syntax checks. '
          'Rust and modules NOT executed.')


if __name__ == "__main__":
    main()
