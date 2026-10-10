#!/usr/bin/env python3
"""Native MSGQ INQ/INFO/DIAG transport with real UIDs in a disposable offline container.

Offline ACLs and revocations are synthetic fixtures, not production migration.
"""
import argparse
import datetime
import hashlib
import sys
import json
from pathlib import Path
import select
import subprocess
import time
import tempfile
import uuid
from runtime_binary_fixture import stage_executables

IMAGE = "ubuntu@sha256:3595d7fc4286a33fad0fd853a4063e654287a9c3787437d7937c94ca3f7a804e"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--program-probes", action="store_true")
    parser.add_argument("--message-files", action="store_true")
    parser.add_argument("--msgf-send", action="store_true")
    parser.add_argument("--cpf-monitors", action="store_true")
    parser.add_argument("--retained-capacity", action="store_true")
    parser.add_argument("--data-area-programs", action="store_true")
    parser.add_argument("--data-queue-ui", action="store_true")
    parser.add_argument("--operator-ui", action="store_true")
    parser.add_argument("--authority-plans", action="store_true")
    parser.add_argument("--job-sessions", action="store_true")
    parser.add_argument("--job-waits", action="store_true")
    args = parser.parse_args()
    if args.cpf_monitors and not (args.msgf_send and args.program_probes):
        parser.error("--cpf-monitors requires --msgf-send --program-probes")
    if args.msgf_send and not (args.message_files and args.program_probes):
        parser.error("--msgf-send requires --message-files --program-probes")
    if args.data_area_programs and not args.program_probes:
        parser.error("--data-area-programs requires --program-probes")
    if args.job_waits and not (args.job_sessions and args.operator_ui):
        parser.error("--job-waits requires --job-sessions and --operator-ui")
    if args.job_sessions and not args.program_probes:
        parser.error("--job-sessions requires --program-probes")
    program_owner = tempfile.TemporaryDirectory(prefix="linux400-program-probes-")
    program_dir = Path(program_owner.name)
    names = ["l400-runtime", "l400-session", "l400-bootstrap", "examples/message_fixture"]
    if args.operator_ui:
        names.append("examples/message_operator_probe")
    if args.data_queue_ui:
        names.append("examples/dtaq_operator_probe")
    paths = [args.bin_dir / binary for binary in names]
    if args.program_probes:
        cl_source = program_dir / "inquiry.clp"
        cl_source.write_text("""PGM
DCL VAR(&NUMBER) TYPE(*CHAR)
DCL VAR(&REPLY) TYPE(*CHAR)
DCL VAR(&STATE) TYPE(*CHAR)
SNDPGMMSG MSG('CL native inquiry') MSGTYPE(*INQ) TOMSGQ(QSYS/FIXMSG) KEY(program-cl) KEYVAR(&NUMBER)
L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY(&NUMBER) WAIT(10) RPY(&REPLY) STATE(&STATE)
SNDPGMMSG MSG(&STATE)
SNDPGMMSG MSG(&REPLY)
SNDPGMMSG MSG('CL native information') MSGTYPE(*INFO) TOMSGQ(QSYS/FIXMSG) KEY(program-cl-info)
ENDPGM
""")
        import os
        environment = dict(os.environ, L400_LIB_PATH=str(args.bin_dir.resolve()))
        subprocess.run([str(args.bin_dir / "clc"), "--input", str(cl_source), "--output", str(program_dir / "native_cl")], env=environment, check=True, capture_output=True, text=True)
        large_source = program_dir / "large.clp"
        large_source.write_text(cl_source.read_text().replace("program-cl", "program-cl-large").replace("CL native inquiry", "CL native inquiry large"))
        subprocess.run([str(args.bin_dir / "clc"), "--input", str(large_source), "--output", str(program_dir / "native_cl_large")], env=environment, check=True, capture_output=True, text=True)
        c_source = program_dir / "inquiry.c"
        c_source.write_text(r'''#include "l400_runtime.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(void) {
 const char *send="SNDPGMMSG TOMSGQ(QSYS/FIXMSG) MSGTYPE(*INQ) KEY(program-c) MSG('C native inquiry')";
 unsigned char number[64], state[64], reply[2049]; uint32_t length;
 if(l400_command_buffer((const unsigned char*)send,strlen(send))) return 1;
 if(l400_result_cstring(0,0,0,number,sizeof number,&length)) return 2;
 unsetenv("L400_RUNTIME_SOCKET"); unsetenv("L400_RUNTIME_FD");
 char wait[256]; snprintf(wait,sizeof wait,"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY(%s) WAIT(10)",number);
 if(l400_command_buffer((const unsigned char*)wait,strlen(wait))) return 3;
 if(l400_result_cstring(0,0,1,state,sizeof state,&length) || strcmp((char*)state,"ANSWERED")) return 4;
 if(l400_result_cstring(0,0,2,reply,sizeof reply,&length)) return 5;
 puts((char*)state); puts((char*)reply); return 0;
}
''')
        subprocess.run(["cc", str(c_source), "-I", "libl400/include", str(args.bin_dir.resolve() / "libl400.a"), "-lm", "-ldl", "-lpthread", "-o", str(program_dir / "native_c")], check=True, capture_output=True, text=True)
        if args.job_sessions:
            batch_source = program_dir / "batch.clp"
            batch_source.write_text(cl_source.read_text().replace("program-cl", "batch-session").replace("CL native inquiry", "Batch session inquiry").replace("WAIT(10)", "WAIT(30)"))
            subprocess.run([str(args.bin_dir / "clc"), "--input", str(batch_source), "--output", str(program_dir / "native_cl_batch")], env=environment, check=True, capture_output=True, text=True)
            names.append("native_cl_batch")
            paths.append(program_dir / "native_cl_batch")
            if args.job_waits:
                for suffix in ["revoke", "crash"]:
                    source=program_dir / ("wait-"+suffix+".clp")
                    source.write_text(batch_source.read_text().replace("batch-session", "batch-wait-"+suffix).replace("Batch session inquiry", "Batch wait "+suffix))
                    binary="native_cl_wait_"+suffix
                    subprocess.run([str(args.bin_dir / "clc"), "--input", str(source), "--output", str(program_dir / binary)], env=environment, check=True, capture_output=True, text=True)
                    names.append(binary)
                    paths.append(program_dir / binary)

        if args.data_area_programs:
            for binary, length, selection in [("area_exact",8,"POS(3) LEN(4)"),("area_large",2000,""),("area_small",3,""),("area_dynamic",3,"LEN(&N)")]:
                source = program_dir / (binary + ".clp")
                source.write_text(f"PGM\nDCL VAR(&DATA) TYPE(*CHAR) LEN({length}) VALUE('OLD')\nDCL VAR(&N) TYPE(*DEC) VALUE(8)\nRTVDTAARA DTAARA(QGPL/AREAPROBE) {selection} CLVAR(&DATA)\nMONMSG MSGID(CPF0000) EXEC(SNDPGMMSG MSG('READ_FAILED'))\nSNDPGMMSG MSG(&DATA)\nENDPGM\n")
                subprocess.run([str(args.bin_dir / "clc"), "--input", str(source), "--output", str(program_dir / binary)], env=environment, check=True, capture_output=True, text=True)
                names.append(binary)
                paths.append(program_dir / binary)

        if args.msgf_send:
            msgf_source = program_dir / "msgf.clp"
            msgf_source.write_text("PGM\nDCL VAR(&NUMBER) TYPE(*CHAR)\nSNDPGMMSG MSGF(QGPL/STATICMSG) MSGID(APP0002) TOMSGQ(QSYS/FIXMSG) KEY(program-cl-msgf) KEYVAR(&NUMBER)\nSNDPGMMSG MSG(&NUMBER)\nENDPGM\n")
            subprocess.run([str(args.bin_dir / "clc"), "--input", str(msgf_source), "--output", str(program_dir / "native_cl_msgf")], env=environment, check=True, capture_output=True, text=True)
            names.append("native_cl_msgf")
            paths.append(program_dir / "native_cl_msgf")
        if args.cpf_monitors:
            for binary, monitor in [("monitor_exact", "CPF0001"), ("monitor_wrong", "CPF12AB"), ("monitor_generic", "CPF0000")]:
                source = program_dir / (binary + ".clp")
                source.write_text("PGM\nSNDPGMMSG MSGF(QGPL/STATICMSG) MSGID(APP9999) TOMSGQ(QSYS/FIXMSG) KEY("+binary+")\nMONMSG MSGID("+monitor+") EXEC(SNDPGMMSG MSG('CAUGHT'))\nSNDPGMMSG MSG('AFTER')\nENDPGM\n")
                subprocess.run([str(args.bin_dir / "clc"), "--input", str(source), "--output", str(program_dir / binary)], env=environment, check=True, capture_output=True, text=True)
                names.append(binary); paths.append(program_dir / binary)
            bad = program_dir / "invalid-monitor.clp"
            bad.write_text("PGM\nMONMSG MSGID(APP0001)\nENDPGM\n")
            rejected = subprocess.run([str(args.bin_dir / "clc"), "--input", str(bad), "--output", str(program_dir / "invalid_monitor")], env=environment, capture_output=True, text=True)
            if rejected.returncode == 0 or (program_dir / "invalid_monitor").exists():
                raise AssertionError("Malformed/non-CPF MONMSG compiled as generic monitor")
        names.extend(["native_cl", "native_c", "native_cl_large"])
        paths.extend([program_dir / "native_cl", program_dir / "native_c", program_dir / "native_cl_large"])
    fixture_owner, staged = stage_executables(paths)
    name = "linux400-message-probe-" + uuid.uuid4().hex
    evidence = {"scope": "Authenticated INQ/INFO/DIAG subset; synthetic offline ACL fixtures; no real activation, full kernel, general RCVMSG, MSGF substitution/translation or gate acceptance", "checks": []}
    started = time.monotonic_ns()
    evidence["reproduction"] = {
        "started_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "argv": sys.argv,
        "seed": None,
        "order": "Fixed script order; UUID names isolate containers, not test choices",
        "source_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        "commands": [],
        "responses": [],
        "daemon_exits": [],
        "container": name,
    }
    created = False
    daemon = None
    clients = []

    def run(*arguments, check=True):
        result = subprocess.run(arguments, capture_output=True, text=True, timeout=30)
        if check and result.returncode:
            raise RuntimeError(result.stdout + result.stderr)
        return result

    def verify(label, condition):
        if not condition:
            raise AssertionError(label)
        evidence["checks"].append(label)
        print("PASS", label, flush=True)

    def response(client):
        if not select.select([client.stdout], [], [], 12)[0]:
            raise TimeoutError("message client response")
        line = client.stdout.readline()
        if not line:
            raise RuntimeError("message client ended: " + client.stderr.read())
        value = json.loads(line)
        evidence["reproduction"]["responses"].append({
            "client_pid": client.pid, "received_ns": time.monotonic_ns() - started,
            "response": value,
        })
        return value

    def client(uid, gid=None):
        gid = uid if gid is None else gid
        process = subprocess.Popen(["docker", "exec", "-i", "--user", f"{uid}:{gid}",
            "-e", "L400_USER=ROOT", "-e", "USER=root", "-e", "L400_GROUPS=ROOT", name,
            "/opt/l400-session", "--socket", "/run/probe/runtime.sock", "--json",
            *(["--structured"] if args.message_files else [])],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1)
        clients.append(process)
        handshake = response(process)
        if handshake["code"] != "CPF0000":
            raise RuntimeError(handshake)
        return process, handshake["session"]

    def command(process, source, succeeds=True, record=True):
        event = {"sequence": len(evidence["reproduction"]["commands"]),
                 "client_pid": process.pid, "source": source, "expected_success": succeeds,
                 "started_ns": time.monotonic_ns() - started}
        evidence["reproduction"]["commands"].append(event)
        process.stdin.write(source + "\n")
        process.stdin.flush()
        result = response(process)
        event.update(response=result, finished_ns=time.monotonic_ns() - started)
        label = "command " + source.split()[0] + (" accepted" if succeeds else " denied")
        valid = (result["code"] == "CPF0000") == succeeds
        if not valid:
            raise AssertionError(label + ": " + str(result))
        if record:
            verify(label, valid)
        return result

    def row(result):
        table = result["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    def close(process):
        if process.stdin:
            process.stdin.close()
            process.stdin = None
        process.communicate(timeout=12)
        clients.remove(process)

    def fixture(mode):
        return run("docker", "exec", name, "/opt/message_fixture", mode, "/data").stdout.strip()

    def ui(mode, number, text, uid=65534):
        output = run("docker", "exec", "--user", f"{uid}:{uid}", "-e", "L400_USER=ROOT", name,
            "/opt/message_operator_probe", "/run/probe/runtime.sock", mode, str(number), text)
        result = json.loads(output.stdout.strip())
        verify("native operator UI " + mode, result["result"] == "passed")
        for capture in result.get("captures", []):
            directory = args.evidence.parent / "display"
            directory.mkdir(parents=True, exist_ok=True)
            path = directory / f"operator-{number}-{uuid.uuid4().hex[:8]}-{capture['width']}x{capture['height']}.json"
            path.write_text(json.dumps(capture) + "\n")

    def paused_ui(mode, number, text, uid=65534):
        process = subprocess.Popen(["docker", "exec", "-i", "--user", f"{uid}:{uid}", "-e", "L400_USER=ROOT", name,
            "/opt/message_operator_probe", "/run/probe/runtime.sock", mode, str(number), text],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1)
        clients.append(process)
        if not select.select([process.stdout], [], [], 12)[0] or process.stdout.readline().strip() != "READY":
            raise RuntimeError("Operator UI did not reach confirmation")
        return process

    def finish_ui(process):
        stdout, stderr = process.communicate("confirm\n", timeout=15)
        clients.remove(process)
        verify("native operator UI revalidation prevents stale reply", process.returncode == 0 and json.loads(stdout.strip())["result"] == "passed")

    def start():
        nonlocal daemon
        daemon = subprocess.Popen(["docker", "exec", name, "sh", "-c",
            "echo $$ > /run/probe/runtime.pid; exec /opt/l400-runtime --root /data --socket /run/probe/runtime.sock"],
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        if not select.select([daemon.stdout], [], [], 15)[0] or "runtime ready" not in daemon.stdout.readline():
            raise RuntimeError("Runtime startup failed")
        run("docker", "exec", name, "chmod", "0666", "/run/probe/runtime.sock")

    def stop():
        nonlocal daemon
        run("docker", "exec", name, "sh", "-c", "kill -TERM $(cat /run/probe/runtime.pid)")
        stdout, stderr = daemon.communicate(timeout=15)
        evidence["reproduction"]["daemon_exits"].append({
            "finished_ns": time.monotonic_ns() - started, "returncode": daemon.returncode,
            "stdout": stdout, "stderr": stderr,
        })
        if daemon.returncode:
            raise RuntimeError(stdout + stderr)
        daemon = None

    try:
        create = ["docker", "create", "--name", name, "--network", "none", "--label", "linux400.purpose=authenticated-messages",
                  "--tmpfs", "/data:rw,mode=0700", "--tmpfs", "/run/probe:rw,mode=0755"]
        for binary in names:
            base = Path(binary).name
            create += ["--mount", f"type=bind,source={staged[base]},target=/opt/{base},readonly"]
        run(*create, IMAGE, "sleep", "600")
        created = True
        run("docker", "start", name)
        run("docker", "exec", name, "sh", "-c", "groupadd -g 1001 compileuser; useradd -u 1001 -g 1001 compileuser; printf linux400-test-only > /data/.synthetic-message-fixture")
        run("docker", "exec", name, "/opt/l400-bootstrap", "--root", "/data", "--quiet")
        original_qsysopr = fixture("fingerprint-qsysopr")
        if args.job_sessions:
            fixture("seed-batch")
            if args.job_waits:
                fixture("seed-batch-waits")
        fixture("seed")
        if args.authority_plans:
            fixture("seed-plan")
        start()
        sender, sender_session = client(1001)
        operator, _ = client(65534)
        verify("sender identity ignores forged profile/group environment", sender_session["uid"] == 1001 and sender_session["profile"] == "COMPILEUSER")
        if args.message_files:
            administrator, _ = client(0)
            command(administrator, "CRTMSGF MSGF(QGPL/STATICMSG) TEXT('Synthetic static catalog')")
            command(administrator, "ADDMSGD MSGF(QGPL/STATICMSG) MSGID(APP0001) MSGTYPE(*INQ) MSG('Continue synthetic operation?')")
            command(sender, "DSPMSGD MSGF(QGPL/STATICMSG)", False)
            command(administrator, "GRTOBJAUT OBJ(QGPL/STATICMSG) OBJTYPE(*MSGF) USER(COMPILEUSER) AUT(*USE)")
            static_definition = row(command(sender, "DSPMSGD MSGF(QGPL/STATICMSG) MSGID(APP0001)"))
            verify("MSGF returns exact static definition to authenticated non-root reader", static_definition == {"MSGID": "APP0001", "MSGTYPE": "*INQ", "TEXT": "Continue synthetic operation?"})
            plain = run("docker", "exec", "--user", "1001:1001", name, "/opt/l400-session", "--socket", "/run/probe/runtime.sock", "--command", "DSPMSGD MSGF(QGPL/STATICMSG) MSGID(APP0001)")
            verify("MSGF plain command renders authorized definition", "APP0001" in plain.stdout and "Continue synthetic operation?" in plain.stdout)
            command(sender, "ADDMSGD MSGF(QGPL/STATICMSG) MSGID(APP0002) MSGTYPE(*INFO) MSG(denied)", False)
            command(administrator, "GRTOBJAUT OBJ(QGPL/STATICMSG) OBJTYPE(*MSGF) USER(COMPILEUSER) AUT(*CHANGE)")
            command(sender, "ADDMSGD MSGF(QGPL/STATICMSG) MSGID(APP0002) MSGTYPE(*DIAG) MSG('Synthetic diagnostic')")
            command(sender, "ADDMSGD MSGF(QGPL/STATICMSG) MSGID(APP0001) MSGTYPE(*INFO) MSG(replacement)", False)
            command(sender, "CRTMSGF MSGF(QGPL/STATICMSG)", False)
            command(sender, "DSPMSGD MSGF(QGPL/STATICMSG) MSGID(APP9999)", False)
            command(administrator, "RVKOBJAUT OBJ(QGPL/STATICMSG) OBJTYPE(*MSGF) USER(COMPILEUSER) AUT(*ALL)")
            command(sender, "DSPMSGD MSGF(QGPL/STATICMSG)", False)
            command(sender, "ADDMSGD MSGF(QGPL/STATICMSG) MSGID(APP0003) MSGTYPE(*INFO) MSG(revoked)", False)
            command(administrator, "GRTOBJAUT OBJ(QGPL/STATICMSG) OBJTYPE(*MSGF) USER(COMPILEUSER) AUT(*USE)")
            if args.msgf_send:
                msgf_raw = "SNDPGMMSG TOMSGQ(QSYS/FIXMSG) KEY(msgf-native) MSGF(QGPL/STATICMSG) MSGID(APP0001)"
                msgf_sent = row(command(sender, msgf_raw))
                msgf_number = msgf_sent["NUMBER"]
                msgf_history = row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({msgf_number})"))
                verify("MSGF inquiry copies exact definition and authenticated origin", msgf_sent["STATE"] == "PENDING" and msgf_history["TEXT"] == "Continue synthetic operation?" and msgf_history["FROM_UID"] == "1001")
                verify("MSGF retry retains original message number", row(command(sender, msgf_raw)) == msgf_sent)
                for invalid in [msgf_raw + " MSG(override)", msgf_raw + " MSGTYPE(*INQ)", msgf_raw.replace(" MSGID(APP0001)", ""), msgf_raw.replace("APP0001", "APP9999"), "SNDPGMMSG TOMSGQ(QSYS/FIXMSG) KEY(msgf-native) MSGTYPE(*INQ) MSG('Continue synthetic operation?')"]:
                    command(sender, invalid, False)
                command(administrator, "RVKOBJAUT OBJ(QGPL/STATICMSG) OBJTYPE(*MSGF) USER(COMPILEUSER) AUT(*ALL)")
                command(sender, msgf_raw, False)
                command(administrator, "GRTOBJAUT OBJ(QGPL/STATICMSG) OBJTYPE(*MSGF) USER(COMPILEUSER) AUT(*USE)")
                verify("MSGF regrant preserves retry identity without re-adoption", row(command(sender, msgf_raw)) == msgf_sent)
                command(operator, f"SNDRPY MSGQ(QSYS/FIXMSG) MSGKEY({msgf_number}) KEY(msgf-reply) RPY('Yes')")
                verify("MSGF inquiry reply uses existing own-wait contract", row(command(sender, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({msgf_number}) WAIT(0)"))["REPLY"] == "Yes")
                application = run("docker", "exec", "--user", "1001:1001", "-e", "L400_RUNTIME_SOCKET=/run/probe/runtime.sock", name, "/opt/native_cl_msgf")
                messages = command(operator, "DSPMSG MSGQ(QSYS/FIXMSG)")["tables"][0]
                cl_message = next(dict(zip(messages["columns"], values)) for values in messages["rows"] if dict(zip(messages["columns"], values))["TEXT"] == "Synthetic diagnostic")
                verify("CL MSGF send returns number and copies diagnostic type", cl_message["STATE"] == "DIAGNOSTIC" and cl_message["NUMBER"] in application.stdout and cl_message["FROM_UID"] == "1001")
                snapshot = json.loads(run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout)
                msgf_record = next(m for m in snapshot["inquiries"] if m["number"] == int(msgf_number))
                verify("MSGF source persists explicit catalog and definition IDs", snapshot["version"] == 3 and msgf_record["source"]["Definition"]["message_id"] == "APP0001" and len(msgf_record["source"]["Definition"]["file_id"]) == 32)
            if args.cpf_monitors:
                def monitor_program(binary):
                    return run("docker", "exec", "--user", "1001:1001", "-e", "L400_RUNTIME_SOCKET=/run/probe/runtime.sock", "-e", "L400_USER=ROOT", name, "/opt/"+binary, check=False)
                result = monitor_program("monitor_exact")
                verify("MONMSG exact CPF handles service failure then resumes", result.returncode == 0 and "CAUGHT" in result.stdout and "AFTER" in result.stdout)
                result = monitor_program("monitor_wrong")
                verify("MONMSG alphanumeric ID never becomes wildcard for another CPF", result.returncode != 0 and "CAUGHT" not in result.stdout and "AFTER" not in result.stdout)
                result = monitor_program("monitor_generic")
                verify("MONMSG CPF0000 retains explicit generic CPF behavior", result.returncode == 0 and "CAUGHT" in result.stdout and "AFTER" in result.stdout)
                command(administrator, "RVKOBJAUT OBJ(QGPL/STATICMSG) OBJTYPE(*MSGF) USER(COMPILEUSER) AUT(*ALL)")
                result = monitor_program("monitor_wrong")
                verify("MONMSG wrong ID cannot hide current authority revocation", result.returncode != 0 and "CAUGHT" not in result.stdout and "AFTER" not in result.stdout)
                command(administrator, "GRTOBJAUT OBJ(QGPL/STATICMSG) OBJTYPE(*MSGF) USER(COMPILEUSER) AUT(*USE)")
            static_catalog = command(sender, "DSPMSGD MSGF(QGPL/STATICMSG)")["tables"]
            verify("MSGF backing file remains private", run("docker", "exec", name, "stat", "-c", "%a", "/data/QGPL/STATICMSG").stdout.strip() == "600")
            static_id = row(command(administrator, "DSPOBJD OBJ(QGPL/STATICMSG) OBJTYPE(*MSGF)"))["ID"]
            close(administrator)
        if args.authority_plans:
            baseline_plan = fixture("fingerprint-plan")
            grants = command(sender, "L400DSPGRANT OBJ(QSYS/PLANMSG)")
            verify("legacy grants include validated rights and live bindings", row(grants)["FORMAT"] == "LEGACY" and row(grants)["RIGHTS"] == "1023" and row(grants)["BINDING"] == "MATCH")
            command(operator, "L400DSPGRANT OBJ(QSYS/FIXMSG)", False)
            command(sender, "L400DSPGRANT OBJ(QSYS/FIXMSG)", False)
            plan_command = "L400AUTPLAN OBJ(QSYS/PLANMSG) OP(PREPARE) PLAN(native-plan)"
            plan = command(sender, plan_command)
            plan_row = row(plan)
            verify("proposal binds authenticated author and object", plan_row["STATE"] == "PREPARED" and plan_row["AUTHOR_UID"] == "1001" and plan_row["AUTHOR_PROFILE"] == "COMPILEUSER" and plan_row["ID"] == "synthetic-native-plan-msgq")
            retried_plan = row(command(sender, plan_command))
            verify("proposal retry preserves baseline and candidate", retried_plan["BASELINE_SHA256"] == plan_row["BASELINE_SHA256"] and retried_plan["CANDIDATE_SHA256"] == plan_row["CANDIDATE_SHA256"])
            command(operator, "L400AUTPLAN OBJ(QSYS/PLANMSG) OP(DISPLAY) PLAN(native-plan)", False)
            command(sender, plan_command.replace("PREPARE", "APPLY"), False)
            command(sender, plan_command + " USER(ROOT)", False)
            verify("prepared proposal never changes authority bytes", fixture("fingerprint-plan") == baseline_plan)
            root_inspector, _ = client(0)
            active = command(root_inspector, "L400DSPGRANT OBJ(QSYS/FIXMSG)")
            table = active["tables"][0]
            entries = [dict(zip(table["columns"], values)) for values in table["rows"]]
            append_only = next(entry for entry in entries if entry["TYPE"] == "USER" and entry["PROFILE"] == "COMPILEUSER")
            verify("granular inspection does not round sender into USE", append_only["RIGHTS"] == "9" and append_only["PROJECTION"] == "*EXCLUDE")
            close(root_inspector)

        if args.data_queue_ui:
            administrator,_=client(0)
            command(administrator,"CRTDTAQ DTAQ(QGPL/UIQ)")
            command(administrator,"GRTOBJAUT OBJ(QGPL/UIQ) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*CHANGE)")
            command(administrator,"SNDDTAQ DTAQ(QGPL/UIQ) MSG(native-head)")
            def queue_rows():
                output=run("docker","exec","--user","0:0",name,"/opt/dtaq_operator_probe","/run/probe/runtime.sock","rows")
                value=json.loads(output.stdout)
                return value["tables"][1]["rows"]
            def queue_ui(mode,paused=False):
                arguments=["docker","exec","-i","--user","1001:1001","-e","L400_USER=ROOT","-e","L400_ROOT=/forged",name,"/opt/dtaq_operator_probe","/run/probe/runtime.sock",mode]
                if paused:
                    process=subprocess.Popen(arguments,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,bufsize=1)
                    clients.append(process)
                    if not select.select([process.stdout],[],[],12)[0] or process.stdout.readline().strip()!="READY":
                        raise RuntimeError("DTAQ UI failed to reach reviewed operation")
                    return process
                output=run(*arguments)
                result=json.loads(output.stdout.strip())
                verify("native authenticated DTAQ UI " + mode,result["result"]=="passed")
                directory=args.evidence.parent/"dtaq-display";directory.mkdir(exist_ok=True)
                (directory/(mode+".json")).write_text(json.dumps(result,indent=2)+"\n")
            queue_ui("read")
            verify("native DTAQ display is non-consuming",len(queue_rows())==1)
            queue_ui("receive-cancel")
            verify("native cancelled FIFO confirmation preserves message",len(queue_rows())==1)
            queue_ui("send")
            rows=queue_rows()
            verify("native DTAQ send uses peer and preserves UTF8 quoting",len(rows)==2 and bytes.fromhex(rows[1][2]).decode()=="native ' ✓")
            queue_ui("receive")
            verify("native confirmed receive consumes exactly current FIFO head",len(queue_rows())==1 and bytes.fromhex(queue_rows()[0][2]).decode()=="native ' ✓")
            command(administrator,"SNDDTAQ DTAQ(QGPL/UIQ) MSG(native-head)")
            for mode,change in [("send-paused","revoke"),("receive-paused","replace"),("refresh-paused","exclude")]:
                before=queue_rows()
                process=queue_ui(mode,True)
                if change=="replace": fixture("replace-uiq-id")
                else:
                    command(administrator,"GRTOBJAUT OBJ(QGPL/UIQ) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT("+("*USE" if change=="revoke" else "*EXCLUDE")+")")
                stdout,stderr=process.communicate("continue\n",timeout=15);clients.remove(process)
                result=json.loads(stdout.strip())
                verify("DTAQ reviewed " + change + " rejects stale operation/cache",process.returncode==0 and result["result"]=="passed")
                verify("DTAQ denied action preserves exact FIFO rows",queue_rows()==before)
                command(administrator,"GRTOBJAUT OBJ(QGPL/UIQ) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*CHANGE)")
            close(administrator)

        source = "SNDPGMMSG TOMSGQ(QSYS/FIXMSG) MSGTYPE(*INQ) KEY(native-one) MSG('Continue native job?')"
        sent = command(sender, source)
        sent_row = row(sent)
        number = sent_row["NUMBER"]
        verify("append-only admission exposes number/state only", set(sent_row) == {"NUMBER", "STATE"} and sent_row["STATE"] == "PENDING")
        command(sender, "DSPMSG MSGQ(QSYS/FIXMSG)", False)
        command(sender, f"SNDRPY MSGQ(QSYS/FIXMSG) MSGKEY({number}) KEY(no) RPY('Spoof')", False)
        command(sender, source + " USER(ROOT)", False)
        read = row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})"))
        verify("operator sees bound original sender and source job", read["FROM_UID"] == "1001" and read["FROM_PROFILE"] == "COMPILEUSER" and read["FROM_JOB"] == sender_session["job_id"])
        command(operator, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})", False)
        verify("raw storage remains inaccessible to sender", run("docker", "exec", "--user", "1001:1001", name, "ls", "/data", check=False).returncode != 0)
        pending = row(command(sender, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})"))
        verify("zero wait preserves pending inquiry", pending["STATE"] == "PENDING" and not pending["REPLY"])
        sender.stdin.write(f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({number}) WAIT(3)\n")
        sender.stdin.flush()
        time.sleep(0.08)
        verify("sender remains waiting for an actual decision", not select.select([sender.stdout], [], [], 0)[0])
        reply = f"SNDRPY MSGQ(QSYS/FIXMSG) MSGKEY({number}) KEY(native-reply) RPY('Proceed native job')"
        command(operator, reply)
        received = response(sender)
        verify("concurrent operator reply resumes own result without queue read", received["code"] == "CPF0000" and row(received)["STATE"] == "ANSWERED" and row(received)["REPLY"] == "Proceed native job")
        command(operator, reply)
        command(operator, reply.replace("Proceed native job", "Conflict"), False)
        command(sender, "DSPMSG MSGQ(QSYS/FIXMSG)", False)
        if args.program_probes:
            for binary, body in [("native_cl", "CL native inquiry"), ("native_c", "C native inquiry"), ("native_cl_large", "CL native inquiry large")]:
                application = subprocess.Popen(["docker", "exec", "--user", "1001:1001", "-e", "L400_RUNTIME_SOCKET=/run/probe/runtime.sock", "-e", "L400_USER=ROOT", name, "/opt/" + binary], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
                clients.append(application)
                deadline = time.monotonic() + 8
                found = None
                while time.monotonic() < deadline:
                    operator.stdin.write("DSPMSG MSGQ(QSYS/FIXMSG)\n")
                    operator.stdin.flush()
                    listing = response(operator)
                    if listing["code"] != "CPF0000":
                        raise RuntimeError(listing)
                    table = listing["tables"][0]
                    for values in table["rows"]:
                        candidate = dict(zip(table["columns"], values))
                        if candidate["TEXT"] == body:
                            found = candidate
                            break
                    if found:
                        break
                    time.sleep(0.03)
                verify(binary + " admission binds real sender UID", found is not None and found["FROM_UID"] == "1001" and found["FROM_PROFILE"] == "COMPILEUSER")
                reply_text = "X" * 1100 if binary == "native_cl_large" else "Reply UTF8 ✓"
                command(operator, f"SNDRPY MSGQ(QSYS/FIXMSG) MSGKEY({found['NUMBER']}) KEY(reply-{binary}) RPY('{reply_text}')")
                stdout, stderr = application.communicate(timeout=15)
                clients.remove(application)
                if binary == "native_cl_large":
                    verify("CL oversized reply fails without partial output", application.returncode != 0 and "X" * 50 not in stdout)
                else:
                    verify(binary + " resumes with ANSWERED and exact UTF8 reply", application.returncode == 0 and "ANSWERED" in stdout and "Reply UTF8 ✓" in stdout)
            listing = command(operator, "DSPMSG MSGQ(QSYS/FIXMSG)")["tables"][0]
            native_info = [dict(zip(listing["columns"], values)) for values in listing["rows"] if dict(zip(listing["columns"], values))["TEXT"] == "CL native information"]
            verify("CL explicit INFO queue stores authenticated history instead of stdout", len(native_info) == 1 and native_info[0]["STATE"] == "INFO" and native_info[0]["FROM_UID"] == "1001")
            missing = run("docker", "exec", "--user", "1001:1001", name, "/opt/native_cl", check=False)
            verify("CL inquiry without authenticated transport fails without local body", missing.returncode != 0 and "CL native inquiry" not in missing.stdout)
            denied_app = run("docker", "exec", "--user", "1:1", "-e", "L400_RUNTIME_SOCKET=/run/probe/runtime.sock", name, "/opt/native_cl", check=False)
            verify("CL inquiry from excluded UID fails without local body", denied_app.returncode != 0 and "CL native inquiry" not in denied_app.stdout)
        if args.data_area_programs:
            administrator, _ = client(0)
            command(administrator,"CRTDTAARA DTAARA(QGPL/AREAPROBE) TYPE(*CHAR) LEN(8) VALUE(ABCX)")
            command(administrator,"GRTOBJAUT OBJ(QGPL/AREAPROBE) OBJTYPE(*DTAARA) USER(COMPILEUSER) AUT(*USE)")
            def area_program(binary, uid=1001, configured=True):
                arguments=["docker","exec","--user",f"{uid}:{uid}","-e","L400_USER=ROOT", "-e","L400_GROUPS=ROOT"]
                if configured:
                    arguments += ["-e","L400_RUNTIME_SOCKET=/run/probe/runtime.sock"]
                return run(*arguments,name,"/opt/"+binary,check=False)
            result=area_program("area_exact")
            verify("CL data area partial retrieval pads declared target and preserves spaces",result.returncode==0 and "CX      \n" in result.stdout and "READ_FAILED" not in result.stdout)
            for binary in ["area_small","area_dynamic"]:
                result=area_program(binary)
                verify("CL data area " + binary + " overflow refuses partial/stale destination", "READ_FAILED" in result.stdout and "ABC" not in result.stdout and "OLD" not in result.stdout)
            result=area_program("area_exact",configured=False)
            verify("CL data area without runtime has no local fallback", "READ_FAILED" in result.stdout and "CX" not in result.stdout and "OLD" not in result.stdout)
            result=area_program("area_exact",uid=65534)
            verify("CL data area peer authority rejects forged environment", "READ_FAILED" in result.stdout and "CX" not in result.stdout)
            command(administrator,"RVKOBJAUT OBJ(QGPL/AREAPROBE) OBJTYPE(*DTAARA) USER(COMPILEUSER) AUT(*ALL)")
            result=area_program("area_exact")
            verify("CL data area revoked USE blocks retrieval", "READ_FAILED" in result.stdout and "CX" not in result.stdout)
            command(administrator,"GRTOBJAUT OBJ(QGPL/AREAPROBE) OBJTYPE(*DTAARA) USER(COMPILEUSER) AUT(*USE)")
            close(administrator)
            close(sender)
            close(operator)
            stop()
            start()
            sender, _ = client(1001)
            operator, _ = client(65534)
            administrator, _ = client(0)
            result=area_program("area_exact")
            verify("CL data area result survives actual runtime restart without consumption",result.returncode==0 and "CX      \n" in result.stdout)
            command(administrator,"DLTOBJ OBJ(QGPL/AREAPROBE) CONFIRM(*YES)")
            large_value="Z"*2000
            command(administrator,"CRTDTAARA DTAARA(QGPL/AREAPROBE) TYPE(*CHAR) LEN(2000) VALUE('"+large_value+"')")
            command(administrator,"GRTOBJAUT OBJ(QGPL/AREAPROBE) OBJTYPE(*DTAARA) USER(COMPILEUSER) AUT(*USE)")
            result=area_program("area_large")
            verify("CL data area retrieves full 2000-byte maximum without truncation",result.returncode==0 and large_value+"\n" in result.stdout and "READ_FAILED" not in result.stdout)
            verify("retrieval never consumes or changes stored data",command(administrator,"RTVDTAARA DTAARA(QGPL/AREAPROBE)")["message"]==large_value)
            close(administrator)

        batch_number = None
        batch_session_id = None
        if args.job_sessions:
            def batch_job():
                return row(command(sender, f"WRKJOB JOB({batch_number})", record=False))
            submitted = command(sender, "SBMJOB CMD(CALL PGM(QGPL/BATCHINQ)) JOB(INQTEST)")
            batch_number = int(submitted["message"].split()[1])
            deadline = time.monotonic() + 12
            batch_message = None
            while batch_message is None:
                current = command(operator, "DSPMSG MSGQ(QSYS/FIXMSG)", record=False)
                table = current["tables"][0]
                batch_message = next((dict(zip(table["columns"], r)) for r in table["rows"] if dict(zip(table["columns"], r))["TEXT"] == "Batch session inquiry"), None)
                if time.monotonic() > deadline:
                    raise TimeoutError("Batch inquiry admission")
                if batch_message is None:
                    time.sleep(0.02)
            job = batch_job()
            batch_session_id = job["SESSION_ID"]
            verify("batch inquiry sender correlates to durable executor session", batch_session_id == batch_message["FROM_JOB"] and batch_session_id != sender_session["job_id"] and batch_message["FROM_UID"] == "1001" and job["STATE"] == "Running")
            if args.job_waits:
                def wait_view(job):
                    return row(command(sender, f"L400DSPWAIT JOB({job})", record=False))
                def await_active(job):
                    deadline=time.monotonic()+10
                    while True:
                        view=wait_view(job)
                        if view["ACTIVE"] == "YES":
                            return view
                        if time.monotonic()>deadline:
                            raise TimeoutError("Effective batch wait registration")
                        time.sleep(0.02)
                effective=await_active(batch_number)
                verify("effective wait binds actual session and message without payload", effective["STATE"]=="WAITING" and effective["SESSION_ID"]==batch_session_id and effective["MSGKEY"]==batch_message["NUMBER"] and "TEXT" not in effective and "REPLY" not in effective)
                command(operator, f"L400DSPWAIT JOB({batch_number})", False)
                command(sender, f"L400DSPWAIT JOB({batch_number}) USER(ROOT)", False)
                ui("job-wait", batch_number, "WAITING", uid=1001)
                paused_wait_ui=paused_ui("job-wait-revoked", batch_number, "WAITING", uid=1001)
            command(operator, f"WRKJOB JOB({batch_number})", False)
            verify("raw session association remains private from sender UID", run("docker", "exec", "--user", "1001:1001", name, "cat", "/data/.scheduler/sessions.json", check=False).returncode != 0)
            before = run("docker", "exec", name, "cat", "/data/.scheduler/sessions.json").stdout
            administrator, _ = client(0)
            command(administrator, "GRTOBJAUT OBJ(QSYS/QBATCH) OBJTYPE(*JOBQ) USER(COMPILEUSER) AUT(*EXCLUDE)")
            verify("queue authority revocation hides historical association", batch_job()["SESSION_ID"] is None)
            if args.job_waits:
                command(sender, f"L400DSPWAIT JOB({batch_number})", False)
                finish_ui(paused_wait_ui)
            verify("association query never repairs revoked authority or rebinding", run("docker", "exec", name, "cat", "/data/.scheduler/sessions.json").stdout == before)
            command(administrator, "GRTOBJAUT OBJ(QSYS/QBATCH) OBJTYPE(*JOBQ) USER(COMPILEUSER) AUT(*USE)")
            if args.job_waits:
                observed=row(command(administrator,f"L400DSPWAIT JOB({batch_number})"))
                verify("job administrator with MSGQ read sees metadata only", observed["ACTIVE"]=="YES" and "TEXT" not in observed and "REPLY" not in observed)
            close(administrator)
            verify("restored fixture rights reveal same immutable association", batch_job()["SESSION_ID"] == batch_session_id)
            command(operator, f"SNDRPY MSGQ(QSYS/FIXMSG) MSGKEY({batch_message['NUMBER']}) KEY(batch-session-reply) RPY('Resume correlated batch')")
            deadline = time.monotonic() + 12
            while batch_job()["STATE"] not in ["Completed", "Failed", "Interrupted"]:
                if time.monotonic() > deadline:
                    raise TimeoutError("Correlated batch completion")
                time.sleep(0.02)
            verify("correlated batch resumes and completes without changing session", batch_job()["STATE"] == "Completed" and batch_job()["SESSION_ID"] == batch_session_id)
            if args.job_waits:
                terminal=wait_view(batch_number)
                verify("answered wait is terminal and never stays active", terminal["STATE"]=="ANSWERED" and terminal["ACTIVE"]=="NO")
                revoked_job=int(command(sender,"SBMJOB CMD(CALL PGM(QGPL/WAITREVOKE)) JOB(WAITREV)")["message"].split()[1])
                revoked_wait=await_active(revoked_job)
                fixture("revoke-sender")
                command(sender,f"L400DSPWAIT JOB({revoked_job})",False)
                deadline=time.monotonic()+10
                while row(command(sender,f"WRKJOB JOB({revoked_job})",record=False))["STATE"]!="Failed":
                    if time.monotonic()>deadline:raise TimeoutError("Revoked wait completion")
                    time.sleep(0.02)
                fixture("restore-sender")
                aborted=wait_view(revoked_job)
                verify("MSGQ revocation aborts wait without replying or resend", aborted["STATE"]=="ABORTED" and aborted["ACTIVE"]=="NO" and row(command(operator,f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({revoked_wait['MSGKEY']})"))["STATE"]=="PENDING")


        if args.operator_ui:
            ui("denied-read", number, "", uid=1001)
            ui_number = row(command(sender, source.replace("native-one", "native-ui")))["NUMBER"]
            ui("cancel", ui_number, "Cancelled UI reply")
            verify("UI cancellation preserves pending inquiry", row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({ui_number})"))["STATE"] == "PENDING")
            fixture("read-only-operator")
            ui("reply-denied", ui_number, "Denied UI reply")
            verify("read-only UI cannot persist reply", row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({ui_number})"))["STATE"] == "PENDING")
            fixture("restore-operator")
            ui_reply = "UI decision UTF8 ✓"
            sender.stdin.write(f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({ui_number}) WAIT(10)\n")
            sender.stdin.flush()
            ui("reply", ui_number, ui_reply)
            resumed = response(sender)
            verify("operator UI reply resumes authenticated sender wait", resumed["code"] == "CPF0000" and row(resumed)["STATE"] == "ANSWERED" and row(resumed)["REPLY"] == ui_reply)
            ui("inspect", ui_number, ui_reply)
            verify("UI reply persisted exactly", row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({ui_number})"))["REPLY"] == ui_reply)
            replaced_number = row(command(sender, source.replace("native-one", "native-ui-replaced")))["NUMBER"]
            paused = paused_ui("replaced", replaced_number, "Never delivered after replacement")
            fixture("replace-queue-id")
            finish_ui(paused)
            fixture("restore-queue-id")
            verify("queue identity replacement preserves unanswered inquiry", row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({replaced_number})"))["STATE"] == "PENDING")
        crashed_job=None
        if args.job_waits:
            crashed_job=int(command(sender,"SBMJOB CMD(CALL PGM(QGPL/WAITCRASH)) JOB(WAITCRASH)")["message"].split()[1])
            crashed_wait=await_active(crashed_job)
        typed_messages = []
        for kind, state in [("*INFO", "INFO"), ("*DIAG", "DIAGNOSTIC")]:
            raw = f"SNDPGMMSG TOMSGQ(QSYS/FIXMSG) MSGTYPE({kind}) KEY(typed-{state}) MSG('Synthetic {state}')"
            sent_typed = row(command(sender, raw))
            typed_number = sent_typed["NUMBER"]
            verify(f"{state} send has no inquiry wait", sent_typed["STATE"] == state and set(sent_typed) == {"NUMBER", "STATE"})
            verify(f"{state} retry preserves number", row(command(sender, raw)) == sent_typed)
            command(sender, raw.replace(kind, "*INQ"), False)
            command(sender, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({typed_number}) WAIT(0)", False)
            command(operator, f"SNDRPY MSGQ(QSYS/FIXMSG) MSGKEY({typed_number}) KEY(typed-reply) RPY('No')", False)
            typed_origin = row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({typed_number})"))["FROM_JOB"]
            typed_messages.append((typed_number, state, typed_origin))
        close(sender)
        close(operator)
        if args.job_waits:
            run("docker","exec",name,"sh","-c","kill -KILL $(cat /run/probe/runtime.pid)")
            daemon.communicate(timeout=15)
            verify("discardable daemon crash terminates wait owner",daemon.returncode!=0)
            daemon=None
        else:
            stop()
        start()
        sender, restarted_session = client(1001)
        operator, _ = client(65534)
        verify("restart uses a fresh job identity", restarted_session["job_id"] != sender_session["job_id"])
        if args.message_files:
            verify("MSGF definitions survive daemon restart", command(sender, "DSPMSGD MSGF(QGPL/STATICMSG)")["tables"] == static_catalog)
            administrator, _ = client(0)
            verify("MSGF recovery preserves object identity", row(command(administrator, "DSPOBJD OBJ(QGPL/STATICMSG) OBJTYPE(*MSGF)"))["ID"] == static_id)
            if args.msgf_send:
                snapshot = json.loads(run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout)
                recovered_record = next(m for m in snapshot["inquiries"] if m["number"] == int(msgf_number))
                verify("MSGF message provenance survives daemon restart", recovered_record == msgf_record and recovered_record["source"]["Definition"]["file_id"] == static_id)
                verify("MSGF retry after restart preserves historical sender job", row(command(sender, msgf_raw))["NUMBER"] == msgf_number and row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({msgf_number})"))["FROM_JOB"] == msgf_history["FROM_JOB"])
            if args.cpf_monitors:
                result = monitor_program("monitor_wrong")
                verify("Restart does not replay or repair a mismatched MONMSG", result.returncode != 0 and "CAUGHT" not in result.stdout and "AFTER" not in result.stdout)


            close(administrator)

        for typed_number, state, typed_origin in typed_messages:
            recovered_typed = row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({typed_number})"))
            verify(f"{state} survives daemon restart without reply", recovered_typed["STATE"] == state and recovered_typed["REPLY"] == "" and recovered_typed["FROM_JOB"] == typed_origin)
        if args.job_sessions:
            recovered_job = row(command(sender, f"WRKJOB JOB({batch_number})"))
            verify("daemon restart preserves historical executor session without adoption", recovered_job["STATE"] == "Completed" and recovered_job["SESSION_ID"] == batch_session_id and recovered_job["SESSION_ID"] != restarted_session["job_id"])
            if args.job_waits:
                historical=wait_view(batch_number)
                interrupted=wait_view(crashed_job)
                verify("restart preserves completed wait without active adoption",historical["STATE"]=="ANSWERED" and historical["ACTIVE"]=="NO")
                verify("crashed active wait recovers interrupted without reexecution", interrupted["STATE"]=="INTERRUPTED" and interrupted["ACTIVE"]=="NO" and interrupted["SESSION_ID"]==crashed_wait["SESSION_ID"] and row(command(sender,f"WRKJOB JOB({crashed_job})"))["STATE"]=="Interrupted")
                verify("crash leaves durable inquiry pending without automatic response",row(command(operator,f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({crashed_wait['MSGKEY']})"))["STATE"]=="PENDING")
                ui("job-wait",crashed_job,"INTERRUPTED",uid=1001)
                ui("job-wait-denied",crashed_job,"INTERRUPTED",uid=65534)


        if args.authority_plans:
            loaded_plan = row(command(sender, "L400AUTPLAN OBJ(QSYS/PLANMSG) OP(DISPLAY) PLAN(native-plan)"))
            verify("new process/session loads proposal without activation", loaded_plan["STATE"] == "PREPARED" and loaded_plan["BASELINE_SHA256"] == plan_row["BASELINE_SHA256"] and fixture("fingerprint-plan") == baseline_plan)
            fixture("corrupt-plan")
            command(sender, plan_command, False)
            corrupt_bytes = run("docker", "exec", name, "cat", "/data/.migration-plans/native-plan.json").stdout
            verify("corrupted proposal remains unchanged", corrupt_bytes == "{}")
            command(sender, plan_command.replace("native-plan", "revoked-plan"))
            fixture("revoke-plan-admin")
            revoked_plan_bytes = fixture("fingerprint-plan")
            command(sender, "L400AUTPLAN OBJ(QSYS/PLANMSG) OP(DISPLAY) PLAN(revoked-plan)", False)
            command(sender, "L400DSPGRANT OBJ(QSYS/PLANMSG)", False)
            verify("admin revocation is not repaired by plan inspection", fixture("fingerprint-plan") == revoked_plan_bytes)

        retry = row(command(sender, source))
        verify("restart retry preserves inquiry number and answered state", retry["NUMBER"] == number and retry["STATE"] == "ANSWERED")
        recovered = row(command(sender, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})"))
        verify("restart returns persisted reply without consuming it", recovered["REPLY"] == "Proceed native job")
        history = row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})"))
        verify("restart retains original source job instead of adopting it", history["FROM_JOB"] == sender_session["job_id"])
        if args.operator_ui:
            ui("inspect", ui_number, ui_reply)
        second = row(command(sender, source.replace("native-one", "native-two")))["NUMBER"]
        timed_out = row(command(sender, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({second}) WAIT(1)"))
        verify("timeout is explicit and leaves inquiry pending", timed_out["STATE"] == "TIMEOUT" and not timed_out["REPLY"])
        sender.stdin.write(f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({second}) WAIT(3)\n")
        sender.stdin.flush()
        time.sleep(0.08)
        fixture("revoke-sender")
        denied = response(sender)
        verify("revocation during wait denies delivery", denied["code"] != "CPF0000" and "tables" not in denied)
        command(sender, source, False)
        if args.msgf_send:
            command(sender, msgf_raw, False)
        for kind, state in [("*INFO", "INFO"), ("*DIAG", "DIAGNOSTIC")]:
            command(sender, f"SNDPGMMSG TOMSGQ(QSYS/FIXMSG) MSGTYPE({kind}) KEY(typed-{state}) MSG('Synthetic {state}')", False)
        command(sender, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})", False)
        paused = paused_ui("revoked", second, "Never delivered after revocation") if args.operator_ui else None
        fixture("revoke-operator")
        if paused is not None:
            finish_ui(paused)
        command(operator, reply, False)
        command(operator, "DSPMSG MSGQ(QSYS/FIXMSG)", False)
        root, _ = client(0)
        pending_after = row(command(root, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({second})"))
        verify("revocation preserves unanswered durable inquiry", pending_after["STATE"] == "PENDING")
        if args.retained_capacity:
            # Only the marked disposable ACL fixture is restored. No new
            # retention policy, consumption, purge or production grant exists.
            fixture("restore-sender")
            fixture("restore-operator")
            existing = command(operator, "DSPMSG MSGQ(QSYS/FIXMSG)")["tables"][0]
            verify("retained fixture starts below the documented queue bound", len(existing["rows"]) < 64)
            for index in range(64 - len(existing["rows"])):
                kind = ["*INQ", "*INFO", "*DIAG"][index % 3]
                command(sender, f"SNDPGMMSG TOMSGQ(QSYS/FIXMSG) MSGTYPE({kind}) KEY(capacity-{index}) MSG('Retained capacity fixture {index}')", record=False)
            full = command(operator, "DSPMSG MSGQ(QSYS/FIXMSG)")["tables"][0]
            verify("all message states count toward retained capacity without eviction", len(full["rows"]) == 64 and all(values in full["rows"] for values in existing["rows"]))
            answer_at_capacity = f"SNDRPY MSGQ(QSYS/FIXMSG) MSGKEY({second}) KEY(capacity-answer) RPY('Answer at capacity')"
            command(operator, answer_at_capacity)
            verify("full queue still accepts a pending inquiry reply", row(command(sender, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({second}) WAIT(0)"))["REPLY"] == "Answer at capacity")
            full = command(operator, "DSPMSG MSGQ(QSYS/FIXMSG)")["tables"][0]
            persisted = run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout
            overflow = "SNDPGMMSG TOMSGQ(QSYS/FIXMSG) MSGTYPE(*INFO) KEY(capacity-overflow) MSG('Must not evict')"
            command(sender, overflow, False)
            verify("literal retry succeeds at capacity with historical identity", row(command(sender, source))["NUMBER"] == number and row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})"))["FROM_JOB"] == sender_session["job_id"])
            if args.msgf_send:
                verify("MSGF retry preserves number at capacity", row(command(sender, msgf_raw))["NUMBER"] == msgf_number)
            command(operator, answer_at_capacity)
            verify("repeated display does not consume retained messages", command(operator, "DSPMSG MSGQ(QSYS/FIXMSG)")["tables"][0] == full)
            fixture("revoke-sender")
            command(sender, source, False)
            fixture("restore-sender")
            fixture("revoke-operator")
            command(operator, "DSPMSG MSGQ(QSYS/FIXMSG)", False)
            fixture("restore-operator")
            verify("full-queue denial and retries leave snapshot byte-identical", run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout == persisted)
            close(sender)
            close(operator)
            close(root)
            stop()
            start()
            sender, _ = client(1001)
            operator, _ = client(65534)
            root, _ = client(0)
            verify("restart retains full mixed queue and all historical origins", command(operator, "DSPMSG MSGQ(QSYS/FIXMSG)")["tables"][0] == full)
            verify("restart keeps full-queue retry and immutable reply", row(command(sender, source))["NUMBER"] == number and row(command(sender, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({second}) WAIT(0)"))["REPLY"] == "Answer at capacity")
            command(operator, answer_at_capacity)
            command(sender, overflow, False)
            verify("restart never frees retained capacity or advances snapshot on denial", run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout == persisted)
        verify("QSYSOPR metadata and permissions stay byte-identical", fixture("fingerprint-qsysopr") == original_qsysopr)
        close(sender)
        close(operator)
        close(root)
        stop()
        evidence["result"] = "passed"
        evidence["image"] = run("docker", "inspect", "--format", "{{.Image}}", name).stdout.strip()
    except Exception as error:
        evidence["result"] = "failed"
        evidence["error"] = str(error)
        raise
    finally:
        for process in clients:
            if process.poll() is None:
                process.terminate()
            try:
                process.communicate(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.communicate()
        if created:
            run("docker", "rm", "-f", name, check=False)
        if daemon is not None:
            daemon.communicate(timeout=10)
        fixture_owner.cleanup()
        program_owner.cleanup()
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")


if __name__ == "__main__":
    main()
