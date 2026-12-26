"""Release contracts/actual GNU diagnostics; no musl/full RC acceptance by fixtures."""
import importlib.util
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
from unittest import mock

SCRIPT = Path(__file__).resolve().parents[1] / "build/rpg_release.py"
SPEC = importlib.util.spec_from_file_location("rpg_release", SCRIPT)
REL = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(REL)
PKG = REL.PKG


def cargo_event(name="probe", path="/fixture/release/probe", opt="3"):
    return {"reason": "compiler-artifact", "target": {"name": name}, "executable": path, "filenames": [path],
            "profile": {"opt_level": opt, "debug_assertions": opt != "3", "test": False}}


def messages(event):
    return "\n".join(json.dumps(v) for v in [event, {"reason": "build-finished", "success": True}]) + "\n"


class ReleaseGateContracts(unittest.TestCase):
    def test_split_cargo_release_uses_one_optimized_instance_and_its_hash(self):
        digest = "abcdef0123456789"
        path = f"/build/release/build/pkg/{digest}/out/libprobe-{digest}.rlib"
        host = json.dumps(cargo_event(path="/build/release/libprobe.rlib", opt="0")) + "\n"
        result = REL.artifact(host + messages(cargo_event(path=path)), "probe", ".rlib")
        self.assertEqual(result[0], Path(path))
        for wrong in [path.replace(digest, "0" * 16, 1), path.replace("out/", "../out/"),
                      path.replace("release/", "debug/"), path.lstrip("/")]:
            with self.subTest(path=wrong), self.assertRaises(ValueError):
                REL.artifact(messages(cargo_event(path=wrong)), "probe", ".rlib")
        with self.assertRaises(ValueError):
            REL.artifact(json.dumps(cargo_event(path=path)) + "\n" + messages(cargo_event(path=path)),
                         "probe", ".rlib")

    def test_runtime_graph_snapshot_rejects_escapes_links_and_basename_collisions(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            target = root / "cargo"
            target.mkdir()
            first = target / "libone.rlib"
            first.write_bytes(b"first")
            second = target / "another" / first.name
            second.parent.mkdir()
            second.write_bytes(b"second")
            outside = root / "outside.so"
            outside.write_bytes(b"outside")
            link = target / "linked.rlib"
            link.symlink_to(first)
            indirect = target / "indirect"
            indirect.symlink_to(second.parent)
            host = cargo_event("l400_rpg_frontend", str(target / "host.rlib"), opt="0")
            prefix = json.dumps(host) + "\n" + json.dumps(cargo_event(path=str(first))) + "\n"
            REL.dependencies(prefix + messages(cargo_event(path=str(first))), target, root / "snapshot")
            self.assertEqual((root / "snapshot" / first.name).read_bytes(), b"first")
            for i, invalid in enumerate([second, outside, link, target / ".." / outside.name, indirect / first.name]):
                with self.subTest(path=invalid), self.assertRaises(ValueError):
                    REL.dependencies(prefix + messages(cargo_event(path=str(invalid))), target, root / str(i))

    def test_native_alpine_targets_keep_their_exact_identity(self):
        for arch in ('x86_64', 'aarch64'):
            self.assertEqual(REL.TARGETS[f"{arch}-alpine-linux-musl"], f"/lib/ld-musl-{arch}.so.1")
        self.assertNotIn("x86_64-alpine-linux-gnu", REL.TARGETS)

    def test_only_the_reported_release_dependency_rlib_is_accepted(self):
        path = "/fixture/release/deps/libprobe-0123456789abcdef.rlib"
        self.assertEqual(REL.artifact(messages(cargo_event(path=path)), "probe", ".rlib")[0], Path(path))
        for wrong in [path.replace("release", "debug"), path.replace("probe", "other"),
                      path.replace("abcdef", "oops"), path.replace("/deps/", "/misc/")]:
            with self.assertRaises(ValueError):
                REL.artifact(messages(cargo_event(path=wrong)), "probe", ".rlib")

    def test_release_profile_requires_successful_unique_actual_cargo_shape(self):
        path, profile = REL.artifact(messages(cargo_event()), "probe", None)
        self.assertEqual(path, Path("/fixture/release/probe"))
        self.assertEqual(profile["opt_level"], "3")
        for text in [messages(cargo_event(opt="0")), messages(cargo_event(path="/fixture/debug/probe")),
                     messages(cargo_event()).replace('"success": true', '"success": false'),
                     messages(cargo_event()) + json.dumps(cargo_event()), ""]:
            with self.assertRaises(ValueError):
                REL.artifact(text, "probe", None)

    def test_runtime_source_inventory_includes_sql_session_and_rejects_changes(self):
        # Existing release constructor now consumes this crate through libl400.
        # Git reads are a fixed snapshot fixture; selection/hash checking is real.
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            snapshot = {
                "Cargo.toml": b'[workspace]\nmembers=["libl400"]\nexclude=["sql_session"]\n',
                "Cargo.lock": b"fixture registry pins\n",
                "libl400/Cargo.toml": b"fixture manifest\n",
                "libl400/src/lib.rs": b"pub mod embedded_sql;\n",
                "examples/order_entry/entry.dds": b"     A          R ENTER\n",
                "sql_session/Cargo.toml": b"fixture SQL session manifest\n",
                "sql_session/Cargo.lock": b"fixture SQL session pins\n",
                "sql_session/src/lib.rs": b"pub trait Driver {}\n",
                "dspf_tui/Cargo.toml": b'[package]\nname="l400-dspf-tui"\n',
                "rpg_frontend/examples/compiler_invoice.rpgle": b"**free\ndcl-s total int(5);\n",
                "rpg_frontend/native_example/fixtures/column_control.rpgle": b"00001D N               S              5I 0\n",
            }
            for name, data in snapshot.items():
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
            commit = "1" * 40
            def git(argv, **kwargs):
                if argv[1:] == ["rev-parse", "HEAD"]:
                    return commit + "\n"
                if argv[1:] == ["ls-files"]:
                    return "\n".join(snapshot) + "\n"
                self.assertEqual(argv[:2], ["git", "show"])
                return snapshot[argv[2].split(":", 1)[1]]
            with mock.patch.object(REL.subprocess, "check_output", side_effect=git):
                _, inputs = REL.source_inputs(root)
                self.assertEqual(inputs["sql_session/src/lib.rs"], PKG.digest(snapshot["sql_session/src/lib.rs"]))
                self.assertIn("sql_session/Cargo.lock", inputs)
                self.assertEqual(inputs["examples/order_entry/entry.dds"], PKG.digest(snapshot["examples/order_entry/entry.dds"]))
                self.assertEqual(inputs["dspf_tui/Cargo.toml"], PKG.digest(snapshot["dspf_tui/Cargo.toml"]))
                for name in ("sql_session/src/lib.rs", "dspf_tui/Cargo.toml", *REL.PROBE_SOURCES.values()):
                    (root / name).write_text("changed input\n")
                    with self.subTest(name=name), self.assertRaisesRegex(ValueError, "Build input differs"):
                        REL.source_inputs(root)
                    (root / name).write_bytes(snapshot[name])

    def test_packaged_probe_and_commit_must_match_the_source_snapshot(self):
        inputs = {name: PKG.digest(name.encode()) for name in REL.PROBE_SOURCES.values()}
        files = {f"probes/{profile}.rpgle": {"sha256": inputs[name]}
                 for profile, name in REL.PROBE_SOURCES.items()}
        commit = "a" * 40
        manifest = {"source_commit": commit, "files": files}
        REL.verify_probes(manifest, commit, inputs)
        with self.assertRaisesRegex(ValueError, "source commit"):
            REL.verify_probes(manifest, "b" * 40, inputs)
        for profile, name in REL.PROBE_SOURCES.items():
            with self.subTest(profile=profile), self.assertRaisesRegex(ValueError, "probe differs"):
                REL.verify_probes(manifest, commit, inputs | {name: "c" * 64})
            with self.assertRaisesRegex(ValueError, "probe differs"):
                REL.verify_probes(manifest, commit, {n: data for n, data in inputs.items() if n != name})

    def receipt_fixture(self, directory):
        manifest = {"source_commit": "a" * 40, "rustc": {"host": "x86_64-unknown-linux-musl", "sha256": "b" * 64},
                    "files": {"bin/rpg400c": {"sha256": "1" * 64, "bytes": 64},
                              "lib/libl400_rpg_frontend.rlib": {"sha256": "2" * 64, "bytes": 65},
                              "lib/libl400.rlib": {"sha256": "3" * 64, "bytes": 66}}}
        receipt = {"schema": REL.RECEIPT, "result": "PASS", "profile": "release", "target": "x86_64-unknown-linux-musl",
                   "ELFs_executed": False, "source_commit": manifest["source_commit"], "source_inputs": {"Cargo.toml": "c" * 64},
                   "rustc": manifest["rustc"], "cargo": {"sha256": "9" * 64, "version": "cargo synthetic profile contract"}, "manifest_sha256": PKG.digest(PKG.canonical(manifest)), "artifacts": {}, "cargo_messages": {}}
        names = {"producer": "bin/rpg400c", "frontend": "lib/libl400_rpg_frontend.rlib", "runtime": "lib/libl400.rlib"}
        for role, (log, name, suffix) in REL.PROFILES.items():
            path = "/fixture/release/" + ("lib" + name + ".rlib" if suffix else name)
            event = cargo_event(name, path)
            data = messages(event).encode()
            (directory / log).write_bytes(data)
            receipt["cargo_messages"][log] = {"bytes": len(data), "sha256": PKG.digest(data)}
            receipt["artifacts"][role] = {**manifest["files"][names[role]], "cargo_profile": event["profile"]}
        path = directory / "release-receipt.json"
        path.write_bytes(PKG.canonical(receipt))
        return manifest, receipt, path

    def test_receipt_binds_profile_target_source_and_payload_bytes(self):
        with tempfile.TemporaryDirectory() as temporary:
            manifest, receipt, path = self.receipt_fixture(Path(temporary))
            self.assertEqual(REL.receipt_check(path, manifest), receipt)
            for key, value in [("profile", "debug"), ("target", "aarch64-unknown-linux-musl"),
                               ("source_commit", "d" * 40), ("manifest_sha256", "e" * 64), ("ELFs_executed", True)]:
                modified = dict(receipt)
                modified[key] = value
                path.write_bytes(PKG.canonical(modified))
                with self.assertRaises(ValueError):
                    REL.receipt_check(path, manifest)

    def test_receipt_rejects_stale_cargo_log_and_changed_artifact_hash(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            manifest, receipt, path = self.receipt_fixture(directory)
            (directory / "cargo-core.jsonl").write_text("changed")
            with self.assertRaisesRegex(ValueError, "evidence hash"):
                REL.receipt_check(path, manifest)
            manifest, receipt, path = self.receipt_fixture(directory)
            receipt["artifacts"]["producer"]["sha256"] = "0" * 64
            path.write_bytes(PKG.canonical(receipt))
            with self.assertRaisesRegex(ValueError, "differs from package"):
                REL.receipt_check(path, manifest)

    def test_gate_rejects_package_built_from_other_sources_before_package_links(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            manifest, receipt, path = self.receipt_fixture(directory)
            args = argparse.Namespace(target="x86_64-unknown-linux-musl", rustc="/fixture/rustc", readelf="/fixture/readelf",
                                      package=directory, build_receipt=path, source=directory)
            report = {"commands": []}
            with mock.patch.object(REL, "preflight", return_value=(manifest["rustc"], Path("/fixture/rustc"), Path("/fixture/readelf"))), \
                    mock.patch.object(PKG, "verify", return_value=manifest), \
                    mock.patch.object(REL, "source_inputs", return_value=("d" * 40, {"Cargo.toml": "d" * 64})), \
                    mock.patch.object(PKG, "check_link", side_effect=AssertionError("must not link stale inputs")):
                with self.assertRaisesRegex(ValueError, "source inputs differ"):
                    REL.gate(args, report)

    def test_abi_interpreter_and_glibc_rejection_contract(self):
        # Only the parser contract is synthetic; actual GNU ELF is inspected below.
        import struct
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            elf = directory / "program"
            data = bytearray(64)
            data[:7] = b"\x7fELF\x02\x01\x01"
            struct.pack_into("<HH", data, 16, 3, 62)
            struct.pack_into("<Q", data, 24, 4096)
            elf.write_bytes(data)
            tool = directory / "readelf"
            tool.write_bytes(b"synthetic parser fixture, never executed")
            for output in [b"Requesting program interpreter: /lib64/ld-linux-x86-64.so.2]",
                           b"Version needs: GLIBC_2.14", b"INTERP unexpected", b"(NEEDED) Shared library: [libx.so]"]:
                with mock.patch.object(PKG, "run", return_value=output):
                    with self.assertRaises(ValueError):
                        REL.abi(elf, "x86_64-unknown-linux-musl", tool, [])
            with mock.patch.object(PKG, "run", return_value=b"No dynamic section; no version information"):
                result = REL.abi(elf, "x86_64-unknown-linux-musl", tool, [])
                self.assertIn("shape alone does not prove musl", result["proof_limit"])


class ReleaseWrapperTests(unittest.TestCase):
    def environment(self, root, **overrides):
        source = root / "source"
        for subdir in ["scripts/build", "scripts/test"]:
            (source / subdir).mkdir(parents=True)
        distribution = source / "scripts/build/build_distribution.sh"
        distribution.write_text('#!/bin/bash\nset -eu\nprintf "build\\n" >> "$CALLS"\nmkdir -p "$OUTPUT_DIR"\nprintf "synthetic, not an ISO" > "$OUTPUT_DIR/$ISO_NAME.iso"\n')
        distribution.chmod(0o755)
        git = root / "git"
        git.write_text("""#!/bin/bash
if [[ $3 == status ]]; then
    if [[ $FAKE_DEFECT == dirty || ( $FAKE_DEFECT == changed && -f $CALLS ) ]]; then
        echo ' M scripts/runtime/install_linux400.sh'
    fi
    exit 0
fi
echo """ + "a" * 40 + "\n")
        git.chmod(0o755)
        for script in ("test_ci_iso_install.py", "test_ci_iso_boot.py", "test_installed_kernel.py",
                       "system_image_probe.py", "installed_ptf_probe.py", "installed_console_probe.py",
                       "installed_services_probe.py", "test_installed_orders.py", "installed_evidence.py",
                       "workday_review.py"):
            shutil.copyfile(Path(__file__).with_name(script), source / "scripts/test" / script)
        inventory = Path("fixtures/installed_checks.json")
        (source / "scripts/test" / inventory.parent).mkdir(exist_ok=True)
        shutil.copyfile(Path(__file__).parent / inventory, source / "scripts/test" / inventory)
        gate = source / "scripts/test/test_release_rc.sh"
        gate.write_text(r'''#!/bin/bash
set -eu
printf "gate:%s\n" "${L400_RELEASE_GATE:-all}" >> "$CALLS"
if [[ "$L400_RELEASE_GATE" == all ]]; then
    evidence="$L400_RC_EVIDENCE_DIR/install-qemu"
    mkdir "$evidence"
    for name in install installed-boot installed-reopen; do
        echo synthetic > "$evidence/$name.log"
    done
    sum=$(sha256sum "$evidence/install.log" | cut -d' ' -f1)
    cat > "$evidence/summary.json" <<EOF
{"status":"passed","source_commit":"$L400_RC_SOURCE_COMMIT","iso_path":"$L400_RC_ISO_PATH",
 "iso_sha256":"$L400_RC_ISO_SHA256","dtaara_marker":"AABBCCDDEEFF",
 "sql_marker":"001122334455",
 "serial_sha256":{"install.log":"$sum","installed-boot.log":"$sum","installed-reopen.log":"$sum"},
 "completed_stages":["install","create","retrieve"]}
EOF
    python3 - "$evidence" "$(dirname "$0")/system_image_probe.py" <<'CLIENT'
import hashlib, json, os, sys, uuid
from pathlib import Path
directory = Path(sys.argv[1])
receipt = directory / 'summary.json'
report = json.loads(receipt.read_text())
def record(name, text):
    (directory / name).write_text(text)
    report['serial_sha256'][name] = hashlib.sha256(text.encode()).hexdigest()
sys.path.insert(0, str(Path(sys.argv[2]).parent))
from installed_console_probe import LOG, steps
offsets = []
trace = ''
oid = 'QA' + report['sql_marker'][:8]
for _, label, result in steps(oid, operations=True):
    trace += f'\x1b[2J\x1b[H{label}\r\n{result}'
    offsets.append(len(trace))
record(LOG, trace)
drive = 'if=virtio,format=qcow2,file=guest.qcow2'
report['disk_only_argv'] = ['-nic', 'none', '-drive', drive]
report['console'] = dict(oid=oid, positions=offsets, operations=True, original_disk=hashlib.sha256(b'fixture').hexdigest(),
                         argv=['-nic', 'none', '-drive', drive + ',snapshot=on'])
key = 'ssh-ed25519 ' + 'A' * 68
record('install.log', f'Clave de host: {key} Linux400\n')
from installed_services_probe import FILES, MENU, labels, profile_steps, steps as service_steps
def persistence(stage):
    def frame(cmd, message, rows=''):
        return f'\x1b[2J\x1b[HCommand Entry\r\nCMD: {cmd}\r\nCPF0000 {message}{rows}\x1b[?25h'
    trace = frame('SESSION', 'Session context')
    if stage == 'create':
        trace += frame('CRTDTAARA DTAARA(QGPL/RCBOOT) TYPE(*CHAR) LEN(12) VALUE(AABBCCDDEEFF)', 'Data area created')
        trace += frame('CRTPF FILE(QGPL/RCSQL)', 'Physical file created')
        trace += frame('WRTPFM FILE(QGPL/RCSQL) KEY(BOOT) DATA(001122334455)', 'Record written: RRN(1)')
    else:
        trace += frame('RTVDTAARA DTAARA(QGPL/RCBOOT)', 'AABBCCDDEEFF')
    trace += frame("RUNSQL SQL('SELECT trim(data) AS val FROM qgpl.rcsql')",
                   'Query completed', '\r\nval\r\n001122334455')
    if os.environ.get('FAKE_DEFECT') == 'unconfirmed-' + stage:
        trace = trace.replace('CPF0000 Query', 'CPF0001 Query')
    return trace

report['operator_controls'] = {}
sessions = report['terminal_sessions'] = {}
for index, stage in enumerate(['create', 'retrieve']):
    trace = persistence(stage)
    offsets = report['operator_controls'][stage] = []
    for _, expected in profile_steps(stage):
        trace += '\x1b[2J\x1b[H' + '\r\n'.join(expected)
        offsets.append(len(trace))
    for request, *parts in service_steps(stage, False) + service_steps(stage, True):
        for expected in [labels(request, parts), MENU]:
            trace += '\x1b[2J\x1b[H' + '\r\n'.join(expected)
            offsets.append(len(trace))
    record(FILES[stage], trace)
    jobs = dict(operone=f'{index}0000001', opertwo=f'{index}0000002')
    if os.environ.get('FAKE_DEFECT') == 'reused-job':
        jobs['opertwo'] = jobs['operone']
    data = dict(jobs=jobs, modes=dict.fromkeys(jobs, 'DEGRADED'), denied=['different-key', 'admin', 'no-pty', 'exec'],
                dimensions=['80x24', '132x27'], permitted_marker=None if index else report['dtaara_marker'])
    lines = []
    for name, size in zip(jobs, data['dimensions']):
        lines.extend([f'PASS {name} {size} {jobs[name]}', f'PASS QTEMP isolation and object authority {name}',
                      f'PASS services visible and operator controls denied {name}',
                      f'PASS help, return, SESSION, signoff {name}'])
    record(f'ssh-{stage}.log', '\n'.join(lines + ['L400-SSH-OK ' + json.dumps(data), '']))
    sessions[stage] = dict(data, server_key_hash=hashlib.sha256(key.encode()).hexdigest())
logs = directory / 'recovery'
logs.mkdir()
(directory / 'guest.qcow2').write_bytes(b'fixture')
helper = Path(sys.argv[2])
restore = report['recovery'] = dict(machine=str(uuid.uuid4()), original_sha256=hashlib.sha256(b'fixture').hexdigest(),
                                    operator_sha256=hashlib.sha256(helper.read_bytes()).hexdigest())
checks = dict(save='PASS encrypted SAVSYS after a clean database checkpoint\n',
              restore='PASS mismatched pin and incorrect identity rejected before any target write\n'
                      'PASS RSTSYS on a blank disk with both partition tables verified\n')
for phase in ['save', 'restore']:
    entry = restore[phase] = dict(uuid=str(uuid.uuid4()), phase=phase, metadata=dict(pool_guid=None, disk_bytes=16 * 1024**3), pin='b' * 64)
    (logs / f'{phase}.log').write_text(checks[phase] + 'L400-IMAGE-OK ' + json.dumps(entry) + '\n')
(logs / 'recovered-boot.log').write_text(persistence('recovery'))
def application(receipt, phase):
    checked = ['restored orders', 'authority decisions']
    actual = 'f' * 64 if phase == os.environ.get('FAKE_DEFECT') else 'e' * 64
    entry = receipt[phase] = dict(uuid=str(uuid.uuid4()), phase=phase, digest=actual, checks=checked)
    (logs / f'application-{phase}.log').write_text(''.join('PASS ' + line + '\n' for line in checked)
                                                 + 'L400-APP-OK ' + json.dumps(entry) + '\n')
restore['recovered_sha256'] = 'c' * 64
application(restore, 'prepare')
application(restore, 'compare')
restore['logs'] = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in logs.glob('*.log')}
logs = directory / 'maintenance'
logs.mkdir()
ptf = report['maintenance'] = dict(original_sha256=restore['recovered_sha256'],
    operator_sha256=hashlib.sha256(helper.with_name('installed_ptf_probe.py').read_bytes()).hexdigest())
ptf['interrupt'] = dict(uuid=str(uuid.uuid4()), phase='interrupt')
(logs / 'interrupt.log').write_text('PASS untrusted signer, bad signature and incompatible prerequisite rejected\n'
                                    'L400-PTF-POWER-LOSS\n')
ptf['screens'] = {}
for phase in ['interrupt', 'schedule', 'remove']:
    active = phase == 'schedule' and os.environ.get('FAKE_DEFECT') != 'wrong-level'
    frame = ('\x1b[2J\x1b[HInstalled PTFs\n\rConfirmed level  0.2.' + str(int(active))
             + '\n\rActive PTFs      ' + str(int(active)) + '\n\rF10=Staging'
             + (' PTFVERIFY' if active else ''))
    text = persistence('ptf') + frame
    frames = ptf['screens'][phase] = [len(text)]
    text += '\x1b[2J\x1b[HPTF Staging'
    frames.append(len(text))
    text += frame
    frames.append(len(text))
    (logs / (phase + '-boot.log')).write_text(text + '\n')
for phase, event in [('schedule', 'RECOVER-APYPTF'), ('remove', 'COMMIT-APYPTF'), ('verify', 'COMMIT-RMVPTF')]:
    entry = ptf[phase] = dict(uuid=str(uuid.uuid4()), phase=phase, last_event=event, base='0.2.0',
        version='0.2.1' if phase == 'remove' else '0.2.0', active=['PTFVERIFY'] if phase == 'remove' else [])
    (logs / (phase + '.log')).write_text('L400-PTF-OK ' + json.dumps(entry) + '\n')
application(ptf, 'recheck')
ptf['logs'] = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in logs.glob('*.log')}
receipt.write_text(json.dumps(report, separators=(',', ':')) + '\n')

# Exercise the same reader as the wrapper with a throwaway transcript.
# This fixture never touches a real medium or a release evidence directory.
orders = directory.parent / 'installed-orders'
if os.environ.get('FAKE_DEFECT') != 'missing-orders':
    orders.mkdir()
    from installed_evidence import expected
    result = dict(checks=expected("application"), result='PASS',
                  scope='isolated installed userland with real local accounts')
    log = orders / 'orders.log'
    log.write_text(''.join('PASS ' + label + '\n' for label in result['checks'])
                   + json.dumps(result, sort_keys=True) + '\n')
    result.update(iso_sha256=report['iso_sha256'], image='sha256:' + '8' * 64,
                  logs_sha256=hashlib.sha256(log.read_bytes()).hexdigest())
    (orders / 'RESULT.json').write_text(json.dumps(result))
    if os.environ.get('FAKE_DEFECT') == 'changed-orders':
        log.write_text('PASS changed\n')
CLIENT
    case "${FAKE_DEFECT:-}" in
        missing-ssh) rm "$evidence/ssh-create.log" ;;
        changed-ssh) echo altered >> "$evidence/ssh-retrieve.log" ;;
        changed-console) echo altered >> "$evidence/console-orders.log" ;;
        wrong-key) sed -i 's/"server_key_hash":"/"server_key_hash":"0/' "$evidence/summary.json" ;;
        lost-recovery) rm "$evidence/recovery/restore.log" ;;
        changed-disk) echo altered >> "$evidence/guest.qcow2" ;;
        changed-recovery) echo altered >> "$evidence/recovery/recovered-boot.log" ;;
        missing-ptf) rm "$evidence/maintenance/interrupt.log" ;;
        changed-ptf) echo altered >> "$evidence/maintenance/remove-boot.log" ;;
        missing) rm "$evidence/summary.json" ;;
        interrupted) sed -i 's/,"retrieve"//' "$evidence/summary.json" ;;
        altered) echo changed >> "$L400_RC_ISO_PATH" ;;
        missing-log) rm "$evidence/installed-reopen.log" ;;
        changed-log) echo changed >> "$evidence/installed-boot.log" ;;
        duplicate-marker) sed -i 's/001122334455/AABBCCDDEEFF/' "$evidence/summary.json" ;;
        wrong-report) sed -i 's/"iso_sha256":"/"iso_sha256":"0/' "$evidence/summary.json" ;;
    esac
fi
exit "${FAKE_GATE_STATUS:-0}"
''')
        gate.chmod(0o755)
        env = dict(os.environ, L400_SRC_DIR=str(source), OUTPUT_DIR=str(root / "output"), CALLS=str(root / "calls"),
                   PATH=str(root) + os.pathsep + os.environ["PATH"], VERSION="0.2.0", ISO_NAME="candidate.iso", ARTIFACT_PROFILE="degraded",
                   L400_RC_EVIDENCE_DIR=str(root / "evidence"), RUN_RC_GATE="1", RUN_E2E_INSTALL="1", L400_RELEASE_GATE="all",
                   RPG_TOOLCHAIN_PACKAGE="/fixture/package", RPG_RUSTC_PATH="/fixture/rustc", L400_RPG_BUILD_RECEIPT="/fixture/receipt")
        env.pop("L400_APK_CACHE", None)  # Synthetic ISOs have no Alpine layers.
        env.pop("L400_MEDIA_TOOLS", None)
        env.update(overrides)
        return env

    def run_wrapper(self, env):
        return subprocess.run(["bash", str(SCRIPT.with_name("build_release_rc.sh"))], env=env, capture_output=True, text=True)

    def test_partial_or_disabled_install_cannot_qualify_rc_before_any_build(self):
        for overrides in [{"L400_RELEASE_GATE": "rpg-package"}, {"L400_RELEASE_GATE": "install-qemu"}, {"RUN_E2E_INSTALL": "0"}, {"RUN_RC_GATE": "invalid"}]:
            with self.subTest(overrides=overrides), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                result = self.run_wrapper(self.environment(root, **overrides))
                self.assertEqual(result.returncode, 2, result.stderr)
                self.assertFalse((root / "calls").exists())
                self.assertFalse((root / "evidence").exists())

    def test_internal_build_never_announces_rc_ready(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            result = self.run_wrapper(self.environment(root, RUN_RC_GATE="0"))
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("RC NOT QUALIFIED", result.stdout)
            self.assertNotIn("RC lista", result.stdout)
            self.assertIn("qualification=internal-not-qualified", (root / "evidence/rc-manifest.env").read_text())
            self.assertEqual((root / "calls").read_text(), "build\n")

    def test_rc_rejects_changes_outside_commit_before_and_during_build(self):
        for state in ("dirty", "changed"):
            with self.subTest(state=state), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                result = self.run_wrapper(self.environment(root, FAKE_DEFECT=state))
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("clean source checkout", result.stderr)
                self.assertEqual((root / "calls").exists(), state == "changed")
                self.assertFalse((root / "evidence/rc-manifest.env").exists())

    def test_rpg_preflight_failure_prevents_distribution_build_and_ready_manifest(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            result = self.run_wrapper(self.environment(root, FAKE_GATE_STATUS="19"))
            self.assertEqual(result.returncode, 19, result.stderr)
            self.assertEqual((root / "calls").read_text(), "gate:rpg-package\n")
            self.assertFalse((root / "evidence/rc-manifest.env").exists())

    def test_existing_evidence_is_preserved_without_starting_another_build(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            env = self.environment(root)
            (root / "evidence").mkdir()
            marker = root / "evidence/rc-manifest.env"
            marker.write_text("previous evidence")
            result = self.run_wrapper(env)
            self.assertEqual(result.returncode, 2)
            self.assertEqual(marker.read_text(), "previous evidence")
            self.assertFalse((root / "calls").exists())

    def test_explicit_media_tools_cannot_silently_use_host_fallbacks(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            env = self.environment(root, L400_MEDIA_TOOLS=str(root))
            (root / "bin").mkdir()
            (root / "OVMF").mkdir()
            shutil.copyfile(SCRIPT.with_name("media_tools.py"), root / "source/scripts/build/media_tools.py")
            result = self.run_wrapper(env)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("mformat", result.stderr)
            self.assertFalse((root / "calls").exists())

    def test_alpine_media_cannot_skip_inventory_or_use_previous_evidence(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            env = self.environment(root, L400_APK_CACHE=str(root / "cache"))
            for name in ("media_inventory.py", "media_tools.py"):
                shutil.copyfile(SCRIPT.with_name(name), root / "source/scripts/build" / name)
            result = self.run_wrapper(env)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("rootfs-build", result.stderr)
            self.assertFalse((root / "evidence/rc-manifest.env").exists())

    def test_full_wrapper_requires_component_then_full_gate_contract(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            result = self.run_wrapper(self.environment(root))
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual((root / "calls").read_text(), "gate:rpg-package\nbuild\ngate:all\n")
            # Synthetic orchestration only: this is not a real RC/ISO acceptance.
            self.assertIn("qualification=full-rc-gates-passed", (root / "evidence/rc-manifest.env").read_text())
            artifact = root / "evidence/artifacts/candidate.iso"
            self.assertEqual(artifact.read_bytes(), b"synthetic, not an ISO")
            digest = hashlib.sha256(artifact.read_bytes()).hexdigest()
            self.assertIn("iso_sha256=" + digest, (root / "evidence/rc-manifest.env").read_text())
            self.assertIn(digest + "  candidate.iso", (root / "evidence/SHA256SUMS").read_text())

    def test_kernel_profile_requires_independent_snapshot_evidence(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            result = self.run_wrapper(self.environment(root, ARTIFACT_PROFILE="full"))
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse((root / "evidence/rc-manifest.env").exists())

    def test_altered_iso_or_incomplete_install_receipt_never_qualifies(self):
        for defect in ("missing", "interrupted", "altered", "missing-log", "changed-log",
                       "duplicate-marker", "wrong-report", "missing-ssh", "changed-ssh", "wrong-key", "reused-job",
                       "changed-console", "lost-recovery", "changed-disk", "changed-recovery", "missing-ptf", "changed-ptf",
                       "unconfirmed-create", "unconfirmed-retrieve", "unconfirmed-recovery", "unconfirmed-ptf",
                       "compare", "recheck", "wrong-level", "missing-orders", "changed-orders"):
            with self.subTest(defect=defect), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                result = self.run_wrapper(self.environment(root, FAKE_DEFECT=defect))
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual((root / "calls").read_text(), "gate:rpg-package\nbuild\ngate:all\n")
                self.assertFalse((root / "evidence/rc-manifest.env").exists())
                self.assertNotIn("RC lista", result.stdout)

    def test_existing_iso_is_never_accepted_as_new_build(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            env = self.environment(root)
            (root / "output").mkdir()
            existing = root / "output/candidate.iso"
            existing.write_text("stale image")
            result = self.run_wrapper(env)
            self.assertEqual(result.returncode, 2)
            self.assertFalse((root / "calls").exists())
            self.assertEqual(existing.read_text(), "stale image")

    def test_component_path_never_loads_common_runtime_or_support_report(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "scripts/build").mkdir(parents=True)
            helper = root / "scripts/build/rpg_release.py"
            helper.write_text('import sys\nprint("synthetic component contract only")\n')
            env = dict(os.environ, L400_SRC_DIR=str(root), L400_RELEASE_GATE="rpg-package", L400_RPG_RUST_HOME="", RPG_TOOLCHAIN_PACKAGE="/fixture/package",
                       RPG_RUSTC_PATH="/fixture/rustc", L400_RPG_BUILD_RECEIPT="/fixture/receipt")
            script = SCRIPT.parents[1] / "test/test_release_rc.sh"
            result = subprocess.run(["bash", str(script)], env=env, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("full RC NOT QUALIFIED", result.stdout)


class ActualCompilerEvidence(unittest.TestCase):
    def test_real_gnu_cargo_profile_and_elf_are_not_musl_acceptance(self):
        rustc = os.environ.get("L400_TEST_RUSTC")
        cargo = os.environ.get("L400_TEST_CARGO")
        readelf = shutil.which("readelf")
        if not rustc or not cargo or not readelf:
            self.skipTest("explicit current Rustc/Cargo/readelf needed for actual diagnostics")
        with tempfile.TemporaryDirectory(prefix="l400-rpg-release-cargo-evidence-") as temporary:
            root = Path(temporary)
            (root / "src").mkdir()
            (root / "Cargo.toml").write_text('[package]\nname="profile-evidence"\nversion="0.0.0"\nedition="2024"\n[workspace]\n')
            (root / "src/main.rs").write_text("fn main() {}\n")
            env = dict(os.environ, RUSTC=rustc, CARGO_TARGET_DIR=str(root / "target"), CARGO_INCREMENTAL="0", RUSTFLAGS="-C debuginfo=0")
            argv = [cargo, "build", "--offline", "--release", "--message-format=json-render-diagnostics"]
            result = subprocess.run(argv, cwd=root, env=env, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            program, profile = REL.artifact(result.stdout, "profile-evidence", None)
            self.assertEqual(profile["opt_level"], "3")
            commands = []
            with self.assertRaisesRegex(ValueError, "GNU/glibc"):
                REL.abi(program, "x86_64-unknown-linux-musl", Path(readelf).resolve(), commands)
            self.assertTrue(commands and commands[-1]["exit"] == 0)
            evidence = os.environ.get("L400_TEST_REAL_EVIDENCE")
            if evidence:
                PKG.new_file(Path(evidence), PKG.canonical({"scope": "actual tiny GNU fixture, not Linux400/musl acceptance",
                    "cargo_argv": argv, "cargo_jsonl": result.stdout, "cargo_stderr": result.stderr, "cargo_profile": profile,
                    "program_sha256": REL.sha(program), "program_executed": False,
                    "readelf_commands": commands, "musl_ABI_result": "REJECTED_GNU_GLIBC_EXPECTED"}))
            # No invocation of program: only Cargo and readelf ran.


if __name__ == "__main__":
    unittest.main()
