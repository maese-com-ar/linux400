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

# Interactive CALL has a 30s execution budget; native admission/sealing and
# nested brokers also need time to return a response. Match the other native
# integration client's 40s transport budget, without changing runtime limits.
RESPONSE_TIMEOUT_SECONDS = 40

IMAGE = "ubuntu@sha256:3595d7fc4286a33fad0fd853a4063e654287a9c3787437d7937c94ca3f7a804e"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--program-probes", action="store_true")
    parser.add_argument("--message-files", action="store_true")
    parser.add_argument("--msgf-send", action="store_true")
    parser.add_argument("--utf8-messages", action="store_true")
    parser.add_argument("--cpf-monitors", action="store_true")
    parser.add_argument("--receipt-confirmation", action="store_true")
    parser.add_argument("--administrative-removal", action="store_true")
    parser.add_argument("--retired-waits", action="store_true")
    parser.add_argument("--retained-capacity", action="store_true")
    parser.add_argument("--data-area-programs", action="store_true")
    parser.add_argument("--logical-data-areas", action="store_true", help="Typed LGL flags, real C/CL, authority and restart; requires --data-area-programs")
    parser.add_argument("--decimal-data-areas", action="store_true", help="Exact DEC areas, real C/CL, grants and restart; requires --data-area-programs")
    parser.add_argument("--data-queue-ui", action="store_true")
    parser.add_argument("--keyed-data-queues", action="store_true")
    parser.add_argument("--keyed-data-queue-ui", action="store_true")
    parser.add_argument("--keyed-comparisons", action="store_true")
    parser.add_argument("--keyed-tui-comparisons", action="store_true")
    parser.add_argument("--operator-ui", action="store_true")
    parser.add_argument("--authority-plans", action="store_true")
    parser.add_argument("--job-sessions", action="store_true")
    parser.add_argument("--job-waits", action="store_true")
    parser.add_argument("--receive-messages", action="store_true")
    parser.add_argument("--consume-messages", action="store_true")
    parser.add_argument("--interactive-log", action="store_true")
    parser.add_argument("--selection-messages", action="store_true")
    parser.add_argument("--batch-spool", action="store_true")
    args = parser.parse_args()
    if (args.keyed_comparisons or args.keyed_data_queue_ui or args.keyed_tui_comparisons) and not args.keyed_data_queues:
        parser.error("keyed comparison/UI probes require --keyed-data-queues")
    if args.retired_waits and not (args.administrative_removal and args.job_waits):
        parser.error("--retired-waits requires --administrative-removal --job-waits")
    if args.administrative_removal and not args.receipt_confirmation:
        parser.error("--administrative-removal requires --receipt-confirmation")
    if args.receipt_confirmation and not args.operator_ui:
        parser.error("--receipt-confirmation requires --operator-ui")
    if args.cpf_monitors and not (args.msgf_send and args.program_probes):
        parser.error("--cpf-monitors requires --msgf-send --program-probes")
    if args.msgf_send and not (args.message_files and args.program_probes):
        parser.error("--msgf-send requires --message-files --program-probes")
    if args.data_area_programs and not args.program_probes:
        parser.error("--data-area-programs requires --program-probes")
    if args.logical_data_areas and not args.data_area_programs:
        parser.error("--logical-data-areas requires --data-area-programs")
    if args.decimal_data_areas and not args.data_area_programs:
        parser.error("--decimal-data-areas requires --data-area-programs")
    if args.job_waits and not (args.job_sessions and args.operator_ui):
        parser.error("--job-waits requires --job-sessions and --operator-ui")
    if args.batch_spool and not (args.job_sessions and args.operator_ui):
        parser.error("--batch-spool requires --job-sessions and --operator-ui")
    if args.selection_messages and not args.receive_messages:
        parser.error("--selection-messages requires --receive-messages")
    if args.consume_messages and not args.receive_messages:
        parser.error("--consume-messages requires --receive-messages")
    if args.receive_messages and not args.program_probes:
        parser.error("--receive-messages requires --program-probes")
    if args.job_sessions and not args.program_probes:
        parser.error("--job-sessions requires --program-probes")
    if args.utf8_messages and not (args.message_files and args.msgf_send):
        parser.error("--utf8-messages requires --message-files and --msgf-send")
    program_owner = tempfile.TemporaryDirectory(prefix="linux400-program-probes-")
    program_dir = Path(program_owner.name)
    names = ["l400-runtime", "l400-session", "l400-bootstrap", "examples/message_fixture"]
    if args.operator_ui:
        names.append("examples/message_operator_probe")
    if args.data_queue_ui or args.keyed_data_queue_ui or args.keyed_tui_comparisons:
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
        if args.receive_messages:
            receive_source = program_dir / "receive.clp"
            receive_source.write_text("PGM\nDCL VAR(&TEXT) TYPE(*CHAR) LEN(2000)\nDCL VAR(&STATE) TYPE(*CHAR) LEN(32)\nDCL VAR(&NUMBER) TYPE(*CHAR) LEN(32)\nRCVMSG MSGQ(QSYS/FIXMSG) MSGKEY(*FIRST) RMV(*NO) WAIT(0) MSG(&TEXT) STATE(&STATE) KEYVAR(&NUMBER)\nSNDPGMMSG MSG(&STATE)\nSNDPGMMSG MSG(&NUMBER)\nSNDPGMMSG MSG(&TEXT)\nENDPGM\n")
            subprocess.run([str(args.bin_dir / "clc"), "--input", str(receive_source), "--output", str(program_dir / "native_cl_receive")], env=environment, check=True, capture_output=True, text=True)
            names.append("native_cl_receive")
            paths.append(program_dir / "native_cl_receive")
        if args.selection_messages:
            source = program_dir / "filter.clp"
            source.write_text("PGM\nDCL VAR(&TEXT) TYPE(*CHAR) LEN(2000)\nDCL VAR(&NUMBER) TYPE(*CHAR) LEN(32)\nRCVMSG MSGQ(QSYS/FIXMSG) MSGTYPE(*DIAG) ATTENDED(*NO) MSG(&TEXT) KEYVAR(&NUMBER)\nSNDPGMMSG MSG(&NUMBER)\nSNDPGMMSG MSG(&TEXT)\nENDPGM\n")
            subprocess.run([str(args.bin_dir / "clc"), "--input", str(source), "--output", str(program_dir / "native_cl_filter")], env=environment, check=True, capture_output=True, text=True)
            names.append("native_cl_filter")
            paths.append(program_dir / "native_cl_filter")
        if args.consume_messages:
            source = program_dir / "consume.clp"
            source.write_text("PGM PARM(&NUMBER)\nDCL VAR(&NUMBER) TYPE(*CHAR) LEN(32)\nDCL VAR(&TEXT) TYPE(*CHAR) LEN(2000)\nDCL VAR(&DELIVERY) TYPE(*CHAR) LEN(32)\nRCVMSG MSGQ(QSYS/FIXMSG) MSGKEY(&NUMBER) RMV(*YES) KEY(native-cl-consume) MSG(&TEXT) DELIVERY(&DELIVERY)\nSNDPGMMSG MSG(&DELIVERY)\nSNDPGMMSG MSG(&TEXT)\nENDPGM\n")
            subprocess.run([str(args.bin_dir / "clc"), "--input", str(source), "--output", str(program_dir / "native_cl_consume")], env=environment, check=True, capture_output=True, text=True)
            names.append("native_cl_consume")
            paths.append(program_dir / "native_cl_consume")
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
            if args.batch_spool:
                source=program_dir / "batch-spool.clp"
                source.write_text("PGM PARM(&KEY)\nDCL VAR(&KEY) TYPE(*CHAR) LEN(64)\nSNDPGMMSG TOMSGQ(QSYS/FIXMSG) MSGTYPE(*INFO) KEY(&KEY) MSG('Synthetic batch output ready')\nL400SPOOL OUTQ(QSYS/BATCHOUT) KEY(&KEY) NAME(REPORT) TEXT('Synthetic batch report')\nENDPGM\n")
                subprocess.run([str(args.bin_dir / "clc"), "--input", str(source), "--output", str(program_dir / "native_cl_batch_spool")], env=environment, check=True, capture_output=True, text=True)
                names.append("native_cl_batch_spool");paths.append(program_dir / "native_cl_batch_spool")
            if args.job_waits:
                for suffix in ["revoke", "crash"]:
                    source=program_dir / ("wait-"+suffix+".clp")
                    source.write_text(batch_source.read_text().replace("batch-session", "batch-wait-"+suffix).replace("Batch session inquiry", "Batch wait "+suffix))
                    binary="native_cl_wait_"+suffix
                    subprocess.run([str(args.bin_dir / "clc"), "--input", str(source), "--output", str(program_dir / binary)], env=environment, check=True, capture_output=True, text=True)
                    names.append(binary)
                    paths.append(program_dir / binary)

        if args.data_area_programs:
            if args.decimal_data_areas:
                from decimal_data_area_probe import prepare as prepare_decimal
                for path in prepare_decimal(program_dir, args.bin_dir.resolve(), environment):
                    names.append(path.name)
                    paths.append(path)
            if args.logical_data_areas:
                from logical_data_area_probe import prepare
                for path in prepare(program_dir, args.bin_dir.resolve(), environment):
                    names.append(path.name)
                    paths.append(path)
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
            if args.utf8_messages:
                utf8_source = program_dir / "utf8.clp"
                utf8_source.write_text("PGM\nDCL VAR(&NAME) TYPE(*CHAR) LEN(32) VALUE('José')\nSNDPGMMSG MSGF(QGPL/STATICMSG) MSGID(APP0003) TOMSGQ(QSYS/FIXMSG) KEY(program-cl-utf8) ARG1(&NAME) ARG2('東京')\nENDPGM\n")
                subprocess.run([str(args.bin_dir / "clc"), "--input", str(utf8_source), "--output", str(program_dir / "native_cl_utf8")], env=environment, check=True, capture_output=True, text=True)
                names.append("native_cl_utf8")
                paths.append(program_dir / "native_cl_utf8")

        if args.receipt_confirmation:
            receipt_source = program_dir / "receipt.clp"
            receipt_source.write_text("PGM\nDCL VAR(&NUMBER) TYPE(*CHAR)\nSNDPGMMSG MSG('CL receipt UTF8 José') MSGTYPE(*INFO) TOMSGQ(QSYS/FIXMSG) KEY(program-cl-receipt) KEYVAR(&NUMBER)\nL400ACKMSG MSGQ(QSYS/FIXMSG) MSGKEY(&NUMBER) KEY(program-cl-receipt-ack)\nENDPGM\n")
            subprocess.run([str(args.bin_dir / "clc"), "--input", str(receipt_source), "--output", str(program_dir / "native_cl_receipt")], env=environment, check=True, capture_output=True, text=True)
            names.append("native_cl_receipt")
            paths.append(program_dir / "native_cl_receipt")
        if args.administrative_removal:
            removal_source = program_dir / "removal.clp"
            removal_source.write_text("PGM\nDCL VAR(&NUMBER) TYPE(*CHAR)\nSNDPGMMSG MSG('CL removal synthetic payload') MSGTYPE(*INFO) TOMSGQ(QSYS/FIXMSG) KEY(program-cl-removal) KEYVAR(&NUMBER)\nL400ACKMSG MSGQ(QSYS/FIXMSG) MSGKEY(&NUMBER) KEY(program-cl-removal-ack)\nL400DLTMSG MSGQ(QSYS/FIXMSG) MSGKEY(&NUMBER) KEY(program-cl-removal-delete)\nENDPGM\n")
            subprocess.run([str(args.bin_dir / "clc"), "--input", str(removal_source), "--output", str(program_dir / "native_cl_removal")], env=environment, check=True, capture_output=True, text=True)
            names.append("native_cl_removal")
            paths.append(program_dir / "native_cl_removal")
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
        if args.cpf_monitors:
            escape_sources = {
                "escape_leaf": "SNDPGMMSG MSG('LEAF_EFFECT') MSGTYPE(*ESCAPE) MSGID(CPF12AB)\nSNDPGMMSG MSG('LEAF_AFTER')",
                "escape_mid": "CALL PGM(QGPL/ESCLEAF)\nSNDPGMMSG MSG('MID_AFTER')",
                "escape_catch": "CALL PGM(QGPL/ESCMID)\nMONMSG MSGID(CPF12AB) EXEC(SNDPGMMSG MSG('CALLER_CAUGHT'))\nSNDPGMMSG MSG('CALLER_AFTER')",
                "escape_program": "MONMSG MSGID(CPF12AB) EXEC(SNDPGMMSG MSG('PROGRAM_CAUGHT'))\nCALL PGM(QGPL/ESCLEAF)\nMONMSG MSGID(CPF0001) EXEC(SNDPGMMSG MSG('WRONG_CAUGHT'))\nSNDPGMMSG MSG('PROGRAM_AFTER')",
                "escape_precedence": "MONMSG MSGID(CPF0000) EXEC(SNDPGMMSG MSG('PROGRAM_CAUGHT'))\nCALL PGM(QGPL/ESCLEAF)\nMONMSG MSGID(CPF12AB) EXEC(SNDPGMMSG MSG('COMMAND_CAUGHT'))\nSNDPGMMSG MSG('COMMAND_AFTER')",
            }
            for binary, body in escape_sources.items():
                source = program_dir / (binary + ".clp")
                source.write_text("PGM\n"+body+"\nENDPGM\n")
                subprocess.run([str(args.bin_dir / "clc"), "--input", str(source), "--output", str(program_dir / binary)], env=environment, check=True, capture_output=True, text=True)
                names.append(binary); paths.append(program_dir / binary)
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
        if not select.select([client.stdout], [], [], RESPONSE_TIMEOUT_SECONDS)[0]:
            raise TimeoutError(f"message client response after {RESPONSE_TIMEOUT_SECONDS}s")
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
            *(["--structured"] if args.message_files or args.keyed_data_queues or args.keyed_comparisons or args.keyed_tui_comparisons or args.logical_data_areas or args.decimal_data_areas else [])],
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
        verify("native operator UI revalidation prevents stale message action", process.returncode == 0 and json.loads(stdout.strip())["result"] == "passed")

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
            if args.batch_spool:
                fixture("seed-batch-spool")
            if args.job_waits:
                fixture("seed-batch-waits")
        fixture("seed")
        if args.cpf_monitors:
            fixture("seed-escape")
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
            verify("MSGF returns exact static definition to authenticated non-root reader", static_definition == {"MSGID": "APP0001", "MSGTYPE": "*INQ", "TEXT": "Continue synthetic operation?", "PARMS": "0"})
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
                for pgm, marker in [("ESCCATCH","CALLER_CAUGHT"),("ESCPROG","PROGRAM_CAUGHT"),("ESCPREC","COMMAND_CAUGHT")]:
                    result = command(sender, f"CALL PGM(QGPL/{pgm})")
                    text = result["message"]
                    verify("Escape "+pgm+" captures exact CPF and executes leaf once", text.count("LEAF_EFFECT") == 1 and marker in text and "LEAF_AFTER" not in text and "MID_AFTER" not in text)
                    if pgm == "ESCPREC":
                        verify("Command monitor precedes generic program monitor", "PROGRAM_CAUGHT" not in text)
                    if pgm == "ESCPROG":
                        verify("Program monitor follows unmatched command monitor", "WRONG_CAUGHT" not in text)
                result = command(sender, "CALL PGM(QGPL/ESCMID)", False)
                verify("Uncaught escape propagates exact alphanumeric CPF across two CALL levels", result["code"] == "CPF12AB" and result["message"].count("LEAF_EFFECT") == 1 and "MID_AFTER" not in result["message"])
                command(sender, "L400RETURNCPF MSGID(CPF12AB)", False)
                verify("Ordinary socket cannot publish private CALL return", command(sender, "CALL PGM(QGPL/ESCCATCH)")["code"] == "CPF0000")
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
                verify("MSGF source persists explicit catalog and definition IDs", snapshot["version"] == 8 and msgf_record["source"]["Definition"]["message_id"] == "APP0001" and len(msgf_record["source"]["Definition"]["file_id"]) == 32)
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
            if args.utf8_messages:
                command(administrator, "ADDMSGD MSGF(QGPL/STATICMSG) MSGID(APP0003) MSGTYPE(*INFO) PARMS(2) MSG('Pedido {1}: {2}')")
                definition = row(command(sender, "DSPMSGD MSGF(QGPL/STATICMSG) MSGID(APP0003)"))
                verify("UTF8 definition exposes declared variables without changing static definitions", definition["PARMS"] == "2" and definition["TEXT"] == "Pedido {1}: {2}")
                raw = "SNDPGMMSG MSGF(QGPL/STATICMSG) MSGID(APP0003) TOMSGQ(QSYS/FIXMSG) KEY(utf8-native) ARG1('José') ARG2('東京 {1}')"
                utf8_sent = command(sender, raw)
                verify("UTF8 retry preserves message number", command(sender, raw)["tables"] == utf8_sent["tables"])
                for invalid in [raw.replace("ARG2('東京 {1}')", ""), raw.replace("ARG1('José')", ""), raw + " ARG3(extra)", raw.replace("ARG1('José')", "ARG1('Otro')"), raw + " MSG(override)", raw.replace("ARG1('José')", "ARG1('" + "é"*129 + "')")]:
                    command(sender, invalid, False)
                rendered = row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({row(utf8_sent)['NUMBER']})"))
                verify("UTF8 expansion preserves non-ASCII text and never reinterprets argument braces", rendered["TEXT"] == "Pedido José: 東京 {1}")
                snapshot = json.loads(run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout)
                record = next(m for m in snapshot["inquiries"] if m["key"] == "utf8-native")
                verify("UTF8 arguments persist with exact authorized provenance", record["source"]["DefinitionArguments"]["arguments"] == ["José", "東京 {1}"] and record["text"] == "Pedido José: 東京 {1}")
                command(administrator, "RVKOBJAUT OBJ(QGPL/STATICMSG) OBJTYPE(*MSGF) USER(COMPILEUSER) AUT(*ALL)")
                command(sender, raw, False)
                command(administrator, "GRTOBJAUT OBJ(QGPL/STATICMSG) OBJTYPE(*MSGF) USER(COMPILEUSER) AUT(*USE)")
                verify("UTF8 retry reauthorizes after grant restoration", command(sender, raw)["tables"] == utf8_sent["tables"])
                if args.program_probes:
                    result = run("docker", "exec", "--user", "1001:1001", "-e", "L400_RUNTIME_SOCKET=/run/probe/runtime.sock", name, "/opt/native_cl_utf8")
                    verify("compiled CL sends declared UTF8 variables through authenticated runtime", result.returncode == 0)
                    snapshot = json.loads(run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout)
                    cl_record = next(m for m in snapshot["inquiries"] if m["key"] == "PROGRAM-CL-UTF8")
                    rendered = row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({cl_record['number']})"))
                    verify("compiled CL preserves character variable and UTF8 literal", rendered["TEXT"] == "Pedido José: 東京")

            static_catalog = command(sender, "DSPMSGD MSGF(QGPL/STATICMSG)")["tables"]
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

        if args.keyed_data_queues:
            administrator, _ = client(0)
            command(administrator, "CRTDTAQ DTAQ(QGPL/KEYEDEQ) SEQ(*KEYED) KEYLEN(2)")
            command(administrator, "GRTOBJAUT OBJ(QGPL/KEYEDEQ) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*CHANGE)")
            command(administrator, "GRTOBJAUT OBJ(QGPL/KEYEDEQ) OBJTYPE(*DTAQ) USER(NOBODY) AUT(*USE)")
            from binary_data_queue_probe import exercise_authorities, verify_reopened
            binary_queue_state = exercise_authorities(administrator, sender, operator, command, verify)
            from fifo_binary_probe import exercise_fifo_authorities, verify_fifo_reopened
            fifo_binary_state = exercise_fifo_authorities(administrator, sender, operator, command, verify)
            from fifo_wait_probe import exercise_authorities as exercise_fifo_wait
            exercise_fifo_wait(administrator, sender, operator, command, verify, response)
            command(sender, "SNDDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00ff) MSG('first ✓')")
            command(sender, "SNDDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(01ff) MSG(other-key)")
            command(sender, "SNDDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00ff) MSG(second)")
            for source in ["RCVDTAQ DTAQ(QGPL/KEYEDEQ)", "RCVDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00) WAIT(0)", "RCVDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00ff) KEYORDER(BAD)"]:
                command(sender, source, False)
            peek = "RCVDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00ff) PEEK(*YES)"
            verify("exact-key peek preserves first UTF8 entry across repeated real peers", command(operator, peek)["message"] == "first ✓" and command(sender, peek)["message"] == "first ✓")
            command(operator, "RCVDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00ff)", False)
            command(administrator, "GRTOBJAUT OBJ(QGPL/KEYEDEQ) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*USE)")
            command(sender, "RCVDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00ff)", False)
            command(sender, "SNDDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00ff) MSG(denied)", False)
            command(administrator, "GRTOBJAUT OBJ(QGPL/KEYEDEQ) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*CHANGE)")
            verify("equal-key read consumes the oldest matching entry", command(sender, "RCVDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00ff)")["message"] == "first ✓")
            verify("different key remains untouched", command(sender, "RCVDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(01ff) PEEK(*YES)")["message"] == "other-key")
            stop(); start(); sender, sender_session = client(1001); operator, _ = client(65534)
            verify_reopened(sender, operator, command, verify, binary_queue_state)
            verify_fifo_reopened(sender, operator, command, verify, fifo_binary_state)
            verify("keyed data survives restart without resurrecting consumed entry", command(sender, peek)["message"] == "second")
            verify("remaining matching entry consumed once after restart", command(sender, "RCVDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00ff)")["message"] == "second")
            command(sender, "RCVDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00ff)", False)
            verify("other key still intact after restart and draining first key", command(operator, "RCVDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(01ff) PEEK(*YES)")["message"] == "other-key")
            if args.keyed_comparisons:
                administrator, _ = client(0)
                for order,expected_key,expected_data in [("EQ","474747","1"),("NE","414141","3"),("LT","414141","3"),("LE","414141","3"),("GT","585858","2"),("GE","474747","1")]:
                    queue="QGPL/ORDER"+order
                    command(administrator,f"CRTDTAQ DTAQ({queue}) SEQ(*KEYED) KEYLEN(3)")
                    command(administrator,f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*CHANGE)")
                    for key,data in [("474747","1"),("585858","2"),("414141","3"),("474747","4")]:command(sender,f"SNDDTAQ DTAQ({queue}) KEYHEX({key}) MSG({data})")
                    raw=f"RCVDTAQ DTAQ({queue}) KEYHEX(474747) KEYORDER({order})"
                    peek=command(sender,raw+" PEEK(*YES)");chosen=row(peek)
                    verify(order+" selects lowest qualifying key with exact returned key",chosen["KEYHEX"]==expected_key and chosen["SEARCH_KEYHEX"]=="474747" and peek["message"]==expected_data)
                    verify(order+" peek does not consume",row(command(sender,raw+" PEEK(*YES)"))["SEQUENCE"]==chosen["SEQUENCE"])
                    verify(order+" read returns the same selected entry",row(command(sender,raw))["SEQUENCE"]==chosen["SEQUENCE"])
                queue="QGPL/ORDERLE"
                # LE GGG already consumed AAA; restart and restore original XXX threshold.
                stop();start();sender,sender_session=client(1001);operator,_=client(65534)
                for data,key in [("1","474747"),("4","474747"),("2","585858")]:
                    got=command(sender,f"RCVDTAQ DTAQ({queue}) KEYHEX(585858) KEYORDER(LE)")
                    verify("IBM LE XXX recovery order "+data,got["message"]==data and row(got)["KEYHEX"]==key)
                command(sender,f"RCVDTAQ DTAQ({queue}) KEYHEX(585858) KEYORDER(LE)",False)

            if args.keyed_tui_comparisons:
                administrator,_=client(0)
                for order,key,data in [("EQ","474747","1"),("NE","414141","3"),("LT","414141","3"),("LE","414141","3"),("GT","585858","2"),("GE","474747","1")]:
                    queue="QGPL/TUI"+order
                    command(administrator,f"CRTDTAQ DTAQ({queue}) SEQ(*KEYED) KEYLEN(3)")
                    command(administrator,f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*CHANGE)")
                    for k,d in [("474747","1"),("585858","2"),("414141","3"),("474747","4")]:command(sender,f"SNDDTAQ DTAQ({queue}) KEYHEX({k}) MSG({d})")
                    original=command(sender,f"RCVDTAQ DTAQ({queue}) KEYHEX(474747) KEYORDER({order}) PEEK(*YES)")
                    probe=run("docker","exec","--user","1001:1001",name,"/opt/dtaq_operator_probe","/run/probe/runtime.sock","order-"+order,queue)
                    report=json.loads(probe.stdout);verify("TUI operator "+order+" preserves search and displays consumed key",report["result"]=="passed")
                    for index,screen in enumerate(report["captures"]):
                        folder=args.evidence.parent/"display";folder.mkdir(exist_ok=True);(folder/f"operator-{order}-{index}-{screen['width']}x{screen['height']}.json").write_text(json.dumps(screen)+"\n")
                    remaining=command(sender,f"DSPDTAQ DTAQ({queue}) KEYHEX(474747) KEYORDER({order})")
                    columns=remaining["tables"][1]["columns"];sequence_index=columns.index("SEQUENCE");sequences=[r[sequence_index] for r in remaining["tables"][1]["rows"]]
                    expected_remaining={"EQ":1,"NE":1,"LT":0,"LE":2,"GT":0,"GE":2}[order]
                    verify("TUI "+order+" consumed only the current first match",row(original)["KEYHEX"]==key and original["message"]==data and row(original)["SEQUENCE"] not in sequences and len(sequences)==expected_remaining)
                    # EQ/LE/GE retain duplicate GGG after consuming GGG/AAA, respectively.
                    if order in ["EQ","GE"]:
                        next_value=command(sender,f"RCVDTAQ DTAQ({queue}) KEYHEX(474747) KEYORDER({order}) PEEK(*YES)")
                        verify("TUI "+order+" leaves next duplicate",next_value["message"]=="4")
                    if order=="LE":
                        # Run the same screen again: original GGG threshold must remain unchanged.
                        again=run("docker","exec","--user","1001:1001",name,"/opt/dtaq_operator_probe","/run/probe/runtime.sock","order-LE",queue)
                        verify("TUI LE repeats original threshold after returned AAA key",json.loads(again.stdout)["result"]=="passed")
                        verify("TUI LE preserves duplicate order",command(sender,f"RCVDTAQ DTAQ({queue}) KEYHEX(474747) KEYORDER(LE) PEEK(*YES)")["message"]=="4")
                def paused_order(mode,change):
                    process=subprocess.Popen(["docker","exec","-i","--user","1001:1001",name,"/opt/dtaq_operator_probe","/run/probe/runtime.sock","order-LE-"+mode,"QGPL/TUILE"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
                    if not select.select([process.stdout],[],[],15)[0] or process.stdout.readline().strip()!="READY":raise RuntimeError("operator confirmation did not become ready")
                    change();out,err=process.communicate("continue\n",timeout=15)
                    if process.returncode:raise RuntimeError(out+err)
                    report=json.loads(out);verify("TUI relational paused "+mode,report["result"]=="passed");return report
                report=paused_order("paused",lambda:command(sender,"SNDDTAQ DTAQ(QGPL/TUILE) KEYHEX(000000) MSG(new-minimum)"))
                verify("TUI reports current selected key after candidate changes and retains threshold",any("Consumed key 000000" in str(c["lines"]) and "LE=474747" in str(c["lines"]) for c in report["captures"]))
                verify("new lower candidate consumed while prior candidate remains",command(sender,"RCVDTAQ DTAQ(QGPL/TUILE) KEYHEX(474747) KEYORDER(LE) PEEK(*YES)")["message"]=="4")
                paused_order("denied",lambda:command(administrator,"GRTOBJAUT OBJ(QGPL/TUILE) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*USE)"))
                verify("relational revocation leaves candidate intact",command(administrator,"RCVDTAQ DTAQ(QGPL/TUILE) KEYHEX(474747) KEYORDER(LE) PEEK(*YES)")["message"]=="4")
                command(administrator,"GRTOBJAUT OBJ(QGPL/TUILE) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*CHANGE)")
                paused_order("denied",lambda:fixture("replace-tui-order-id"))
                verify("relational identity replacement rejects stale consume and preserves data",command(sender,"RCVDTAQ DTAQ(QGPL/TUILE) KEYHEX(474747) KEYORDER(LE) PEEK(*YES)")["message"]=="4")
                stop();start();sender,sender_session=client(1001);operator,_=client(65534)
                verify("relational TUI results persist after restart without replay",command(sender,"RCVDTAQ DTAQ(QGPL/TUILE) KEYHEX(474747) KEYORDER(LE) PEEK(*YES)")["message"]=="4")


            if args.keyed_data_queue_ui:
                administrator, _ = client(0)
                command(sender,"SNDDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00ff) MSG(keyed-head)")
                def keyed_ui(mode):
                    out=run("docker","exec","--user","1001:1001",name,"/opt/dtaq_operator_probe","/run/probe/runtime.sock","keyed-"+mode)
                    result=json.loads(out.stdout);verify("keyed UI "+mode,result["result"]=="passed")
                    for screen in result["captures"]:
                        path=args.evidence.parent/"display";path.mkdir(exist_ok=True);(path/f"keyed-{mode}-{screen['width']}x{screen['height']}.json").write_text(json.dumps(screen)+"\n")
                for mode in ["invalid","read","receive-cancel"]:keyed_ui(mode)
                verify("key selection view and cancelled consume leave head intact",command(sender,"RCVDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00ff) PEEK(*YES)")["message"]=="keyed-head")
                keyed_ui("send");keyed_ui("receive")
                verify("keyed UI consumes oldest matching entry rather than selected row",command(sender,"RCVDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00ff) PEEK(*YES)")["message"]=="native ' ✓")
                verify("keyed UI never touches foreign key",command(operator,"RCVDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(01ff) PEEK(*YES)")["message"]=="other-key")
                process=subprocess.Popen(["docker","exec","-i","--user","1001:1001",name,"/opt/dtaq_operator_probe","/run/probe/runtime.sock","keyed-receive-paused"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
                if not select.select([process.stdout],[],[],15)[0] or process.stdout.readline().strip()!="READY":raise RuntimeError("keyed review did not become ready")
                command(administrator,"GRTOBJAUT OBJ(QGPL/KEYEDEQ) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*USE)")
                out,err=process.communicate("continue\n",timeout=15);verify("keyed UI rejects revoked reviewed consume and purges cache",process.returncode==0 and json.loads(out)["result"]=="passed")
                verify("revoked keyed UI preserved exact current head",command(operator,"RCVDTAQ DTAQ(QGPL/KEYEDEQ) KEYHEX(00ff) PEEK(*YES)")["message"]=="native ' ✓")
                command(administrator,"GRTOBJAUT OBJ(QGPL/KEYEDEQ) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*CHANGE)")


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
        history_session = sender_session
        if args.data_area_programs:
            administrator, _ = client(0)
            command(administrator,"CRTDTAARA DTAARA(QGPL/AREAPROBE) TYPE(*CHAR) LEN(8) VALUE(ABCX)")
            command(administrator,"GRTOBJAUT OBJ(QGPL/AREAPROBE) OBJTYPE(*DTAARA) USER(COMPILEUSER) AUT(*USE)")
            if args.logical_data_areas:
                from logical_data_area_probe import exercise as exercise_logical
                # The program adapter is defined below and the logical run is
                # placed immediately before the already-required restart.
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
            if args.logical_data_areas:
                logical_state = exercise_logical(administrator, client, command, close, verify, area_program, run, name)
            if args.decimal_data_areas:
                from decimal_data_area_probe import exercise_authorities as exercise_decimal
                decimal_state = exercise_decimal(administrator, client, command, close, verify, area_program, run, name)
            close(administrator)
            close(sender)
            close(operator)
            stop()
            start()
            sender, history_session = client(1001)
            operator, _ = client(65534)
            administrator, _ = client(0)
            result=area_program("area_exact")
            verify("CL data area result survives actual runtime restart without consumption",result.returncode==0 and "CX      \n" in result.stdout)
            if args.logical_data_areas:
                from logical_data_area_probe import verify_reopened as verify_logical_reopened
                verify_logical_reopened(administrator, command, verify, area_program, logical_state)
            if args.decimal_data_areas:
                from decimal_data_area_probe import verify_reopened as verify_decimal_reopened
                verify_decimal_reopened(administrator, command, verify, area_program, decimal_state)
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
                running_log = command(sender, f"DSPJOBLOG JOB({batch_number})")
                verify("running batch job log records durable command intents before final output", "Command history:" in running_log["message"] and "L400WAITMSG INTENT" in running_log["message"] and "Final result not yet recorded" in running_log["message"])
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
                completed_log = command(sender, f"DSPJOBLOG JOB({batch_number})")
                verify("completed job log links inquiry number and command outcomes without private arguments", f"ref={batch_message['NUMBER']}" in completed_log["message"] and "SNDPGMMSG CPF0000" in completed_log["message"] and "L400WAITMSG CPF0000" in completed_log["message"] and "Resume correlated batch" not in completed_log["message"].split("Command history:\n", 1)[1])
                command(operator, f"DSPJOBLOG JOB({batch_number})", False)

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
        batch_spool_history = []
        if args.batch_spool:
            administrator, _ = client(0)
            command(administrator,"CRTOUTQ OUTQ(QSYS/BATCHOUT)")
            command(administrator,"GRTOBJAUT OBJ(QSYS/BATCHOUT) OBJTYPE(*OUTQ) USER(*PUBLIC) AUT(*EXCLUDE)")
            command(administrator,"GRTOBJAUT OBJ(QSYS/BATCHOUT) OBJTYPE(*OUTQ) USER(COMPILEUSER) AUT(*CHANGE)")
            for key in ["first-job-spool", "second-job-spool"]:
                job_number=int(command(sender,f"SBMJOB CMD(CALL PGM(QGPL/BATCHSPL) PARM('{key}')) JOB(SAME)")["message"].split()[1])
                deadline=time.monotonic()+10
                while True:
                    job_row=row(command(sender,f"WRKJOB JOB({job_number})",record=False))
                    if job_row["STATE"] in ["Completed","Failed","Interrupted"]:break
                    if time.monotonic()>deadline:raise TimeoutError("Batch spool completion")
                    time.sleep(0.02)
                verify("batch output producer completes with durable session",job_row["STATE"]=="Completed" and bool(job_row["SESSION_ID"]))
                scoped=command(sender,f"WRKSPLF JOB({job_number})")
                verify("same named jobs select only exact number and executor session",len(scoped["tables"][0]["rows"])==1)
                output=row(scoped)
                verify("spool metadata correlates immutable job session and producer",output["JOB"]==str(job_number) and output["SESSION_ID"]==job_row["SESSION_ID"] and output["UID"]=="1001" and output["USER"]=="COMPILEUSER")
                message_table=command(operator,"DSPMSG MSGQ(QSYS/FIXMSG)")["tables"][0]
                correlated=[dict(zip(message_table["columns"],values)) for values in message_table["rows"] if dict(zip(message_table["columns"],values))["FROM_JOB"]==output["SESSION_ID"]]
                verify("batch message and spool share exact authenticated executor origin",len(correlated)==1 and correlated[0]["FROM_UID"]==output["UID"] and correlated[0]["FROM_PROFILE"]==output["USER"] and correlated[0]["STATE"]=="INFO")
                job_log=command(sender,f"DSPJOBLOG JOB({job_number})")
                verify("native batch job log records spool reference without report payload",f"ref={output['NUMBER']}" in job_log["message"] and "L400SPOOL CPF0000" in job_log["message"] and "Synthetic batch report" not in job_log["message"])
                verify("same batch log records message and spool command references",f"SNDPGMMSG CPF0000 ref={correlated[0]['NUMBER']}" in job_log["message"] and f"L400SPOOL CPF0000 ref={output['NUMBER']}" in job_log["message"])
                ui("job-spool",job_number,output["NUMBER"],uid=1001)
                batch_spool_history.append((job_number,output))
            command(operator,f"WRKSPLF JOB({batch_spool_history[0][0]})",False)
            ui("job-spool-denied",batch_spool_history[0][0],"",uid=65534)
            paused=paused_ui("job-spool-revoked",batch_spool_history[0][0],batch_spool_history[0][1]["NUMBER"],uid=1001)
            command(administrator,"GRTOBJAUT OBJ(QSYS/QBATCH) OBJTYPE(*JOBQ) USER(COMPILEUSER) AUT(*EXCLUDE)")
            command(sender,f"WRKSPLF JOB({batch_spool_history[0][0]})",False)
            finish_ui(paused)
            command(administrator,"GRTOBJAUT OBJ(QSYS/QBATCH) OBJTYPE(*JOBQ) USER(COMPILEUSER) AUT(*USE)")
            command(administrator,"L400CRTWTR OUTQ(QSYS/BATCHOUT) WTR(JOBWTR) DEST(JOBSINK)")
            for job_number, output in batch_spool_history:
                command(administrator,"L400RUNWTR WTR(JOBWTR)")
                delivered=row(command(sender,f"WRKSPLF JOB({job_number})"))
                verify("synthetic writer delivery preserves original batch association",delivered["STATE"]=="Delivered" and delivered["SESSION_ID"]==output["SESSION_ID"] and delivered["NUMBER"]==output["NUMBER"])
            close(administrator)

        if args.receive_messages:
            snapshot_before_receive = run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout
            first = row(command(operator, "RCVMSG MSGQ(QSYS/FIXMSG) MSGKEY(*FIRST) RMV(*NO) WAIT(0)"))
            received = row(command(operator, f"RCVMSG MSGQ(QSYS/FIXMSG) MSGKEY({first['NUMBER']}) RMV(*NO) WAIT(0)"))
            verify("non-consuming reception repeats same authorized message without ACK", received == first and received["DELIVERY"] == "RECEIVED")
            command(sender, f"RCVMSG MSGQ(QSYS/FIXMSG) MSGKEY({first['NUMBER']})", False)
            command(operator, "RCVMSG MSGQ(QSYS/FIXMSG) RMV(*YES)", False)
            timed = row(command(operator, "RCVMSG MSGQ(QSYS/FIXMSG) MSGKEY(999999) WAIT(1)"))
            verify("receive timeout does not imply reply or receipt", timed["STATE"] == "TIMEOUT" and timed["TEXT"] == "" and timed["ATTENDED"] == "NO")
            application = run("docker", "exec", "--user", "65534:65534", "-e", "L400_RUNTIME_SOCKET=/run/probe/runtime.sock", name, "/opt/native_cl_receive")
            verify("CL receive bridge returns current authorized message and state", first["TEXT"] in application.stdout and first["NUMBER"] in application.stdout and first["STATE"] in application.stdout)
            denied_receive = run("docker", "exec", "--user", "1001:1001", "-e", "L400_RUNTIME_SOCKET=/run/probe/runtime.sock", name, "/opt/native_cl_receive", check=False)
            verify("CL receive denial has no local fallback or private output", denied_receive.returncode != 0 and first["TEXT"] not in denied_receive.stdout)
            verify("native reception leaves durable message store byte-identical", snapshot_before_receive == run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout)

        if args.consume_messages:
            native_number = row(command(sender, "SNDPGMMSG TOMSGQ(QSYS/FIXMSG) MSGTYPE(*INFO) KEY(native-consume-source) MSG('Synthetic CL consuming receive')"))["NUMBER"]
            application = run("docker", "exec", "--user", "65534:65534", "-e", "L400_RUNTIME_SOCKET=/run/probe/runtime.sock", name, "/opt/native_cl_consume", native_number)
            verify("native CL consuming bridge confirms and returns preserved body", "ATTENDED" in application.stdout and "Synthetic CL consuming receive" in application.stdout)
            confirmed = run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout
            application = run("docker", "exec", "--user", "65534:65534", "-e", "L400_RUNTIME_SOCKET=/run/probe/runtime.sock", name, "/opt/native_cl_consume", native_number)
            verify("new authenticated CL session recovers explicit receipt", "REPLAY" in application.stdout and "Synthetic CL consuming receive" in application.stdout)
            verify("native consuming replay leaves snapshot unchanged", confirmed == run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout)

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
            if args.receive_messages:
                received_typed = row(command(operator, f"RCVMSG MSGQ(QSYS/FIXMSG) MSGKEY({typed_number})"))
                verify(f"RCVMSG receives {kind} without treating it as inquiry reply", received_typed["TYPE"] == kind and received_typed["STATE"] == state and received_typed["REPLY"] == "" and received_typed["FROM_JOB"] == typed_origin)

            if args.selection_messages:
                before_filter = run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout
                select_type = f"RCVMSG MSGQ(QSYS/FIXMSG) MSGTYPE({kind}) ATTENDED(*NO)"
                selected = row(command(operator, select_type))
                verify(f"{state} selection chooses oldest matching retained message without cursor", selected == row(command(operator, select_type)) and selected["TYPE"] == kind and selected["ATTENDED"] == "NO")
                command(operator, f"RCVMSG MSGQ(QSYS/FIXMSG) MSGKEY({typed_number}) RMV(*YES) KEY(invalid-filter) MSGTYPE({kind})", False)
                if kind == "*DIAG":
                    application = run("docker", "exec", "--user", "65534:65534", "-e", "L400_RUNTIME_SOCKET=/run/probe/runtime.sock", name, "/opt/native_cl_filter")
                    verify("native CL filtered selection forwards type and attendance without fallback", selected["NUMBER"] in application.stdout and selected["TEXT"] in application.stdout)
                verify(f"{state} filtered selection and denied consumption leave store byte-identical", before_filter == run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout)
            if args.consume_messages:
                consume = f"RCVMSG MSGQ(QSYS/FIXMSG) MSGKEY({typed_number}) RMV(*YES) KEY(consume-{state})"
                command(sender, consume, False)
                attended = row(command(operator, consume))
                verify(f"explicit {state} consumption preserves payload and origin", attended["ATTENDED"] == "YES" and attended["DELIVERY"] == "ATTENDED" and attended["TEXT"] == f"Synthetic {state}" and attended["FROM_JOB"] == typed_origin)
                confirmed = run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout
                verify(f"explicit {state} receipt retry is replay", row(command(operator, consume))["DELIVERY"] == "REPLAY")
                command(operator, consume.replace(f"consume-{state}", f"conflict-{state}"), False)
                verify(f"{state} receipt conflict and replay preserve snapshot", confirmed == run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout)
                if args.selection_messages:
                    retained = row(command(operator, f"RCVMSG MSGQ(QSYS/FIXMSG) MSGKEY({typed_number}) MSGTYPE({kind}) ATTENDED(*YES)"))
                    absent = row(command(operator, f"RCVMSG MSGQ(QSYS/FIXMSG) MSGKEY({typed_number}) MSGTYPE({kind}) ATTENDED(*NO)"))
                    verify(f"{state} attendance selection preserves confirmed history and excludes mismatched record", retained["ATTENDED"] == "YES" and retained["NUMBER"] == typed_number and absent["STATE"] == "EMPTY" and absent["TEXT"] == "")

            typed_messages.append((typed_number, state, typed_origin))
        if args.job_waits:
            # This unanswered job occupies the fixture's single batch slot.
            # Start it after the spool producers and immediately before crash
            # qualification, preserving the real queue admission limits.
            crashed_job=int(command(sender,"SBMJOB CMD(CALL PGM(QGPL/WAITCRASH)) JOB(WAITCRASH)")["message"].split()[1])
            crashed_wait=await_active(crashed_job)
        if args.interactive_log:
            def history_events(session_id, through=None):
                events, cursor = [], 1
                while through is None or cursor <= through:
                    table = command(sender, f"L400DSPSESSIONLOG SESSION({session_id}) FROM({cursor})", record=False)["tables"][0]
                    values = table["rows"]
                    if not values:
                        if through is not None:
                            raise AssertionError("Missing interactive history page")
                        break
                    if len(values) > 128:
                        raise AssertionError("Oversized interactive history page")
                    events.extend(dict(zip(table["columns"], item)) for item in values if through is None or int(item[0]) <= through)
                    next_cursor = int(values[-1][0]) + 1
                    if next_cursor <= cursor:
                        raise AssertionError("Interactive history page made no progress")
                    cursor = next_cursor
                return events

            pending = command(sender, "L400DSPSESSIONLOG CLASS(*PENDING)")["tables"][0]["rows"]
            verify("pending log selection excludes resolved command intents", len(pending) == 1 and pending[0][2] == "L400DSPSESSIONLOG" and pending[0][4] is None)
            # Pin the authenticated observation's sequence. Reading our own log
            # adds observations, so chasing EOF would also chase these queries.
            through = int(pending[0][0])
            events = history_events(history_session["job_id"], through)
            verify("native paginated history preserves every sequence through the selected observation", [int(event["SEQUENCE"]) for event in events] == list(range(1, through + 1)))
            # The data-area probe may have restarted the service. Keep the
            # original message producer distinct from the current reader job.
            producer_events = events if history_session["job_id"] == sender_session["job_id"] else history_events(sender_session["job_id"])
            verify("interactive sequence binds successful send to durable message number", any(e["COMMAND"] == "SNDPGMMSG" and e["CODE"] == "CPF0000" and e["REFERENCE"] == number for e in producer_events))
            command(operator, f"L400DSPSESSIONLOG SESSION({sender_session['job_id']})", False)
            failed = command(sender, "L400DSPSESSIONLOG CLASS(*ERROR)")["tables"][0]
            verify("interactive error classification does not expose private response text", bool(failed["rows"]) and all(values[5] == "*ERROR" and values[4] != "CPF0000" for values in failed["rows"]) and "Continue native job?" not in json.dumps(failed))
            verify("interactive positive sequence selection narrows history", command(sender, "L400DSPSESSIONLOG FROM(999999)")["tables"][0]["rows"] == [])
            interactive_before = json.loads(run("docker", "exec", name, "cat", f"/data/.interactive-logs/{history_session['job_id']}.json").stdout)
            verify("interactive durable history omits request arguments and private message bodies", "native-one" not in json.dumps(interactive_before) and "Continue native job?" not in json.dumps(interactive_before))
        close(sender)
        close(operator)
        if args.interactive_log:
            crash_reader, crash_session = client(1001)
            command(crash_reader, "L400DSPSESSIONLOG")
            crash_before = json.loads(run("docker", "exec", name, "cat", f"/data/.interactive-logs/{crash_session['job_id']}.json").stdout)
            verify("live interactive history has no fabricated closure", crash_before["closure"] is None)
        if args.job_waits or args.interactive_log:
            run("docker","exec",name,"sh","-c","kill -KILL $(cat /run/probe/runtime.pid)")
            daemon.communicate(timeout=15)
            verify("discardable daemon crash terminates runtime owner",daemon.returncode!=0)
            daemon=None
        else:
            stop()
        start()
        sender, restarted_session = client(1001)
        operator, _ = client(65534)
        verify("restart uses a fresh job identity", restarted_session["job_id"] != history_session["job_id"])
        if args.interactive_log:
            recovered = command(sender, f"L400DSPSESSIONLOG SESSION({history_session['job_id']})")
            interactive_after = json.loads(run("docker", "exec", name, "cat", f"/data/.interactive-logs/{history_session['job_id']}.json").stdout)
            verify("interactive restart preserves exact history without adopting old session", interactive_after["events"] == interactive_before["events"] and interactive_after.get("pages", []) == interactive_before.get("pages", []) and interactive_after["session"] == history_session["job_id"] and "closure=CLOSED" in recovered["message"])
            command(operator, f"L400DSPSESSIONLOG SESSION({sender_session['job_id']})", False)
            crashed = command(sender, f"L400DSPSESSIONLOG SESSION({crash_session['job_id']})")
            crash_after = json.loads(run("docker", "exec", name, "cat", f"/data/.interactive-logs/{crash_session['job_id']}.json").stdout)
            verify("crash retains open interactive observations without invented closure or replay", crash_after == crash_before and "closure=OPEN" in crashed["message"] and "does not prove liveness" in crashed["message"])
            verify("unknown connection closure does not fabricate pending commands", command(sender, f"L400DSPSESSIONLOG SESSION({crash_session['job_id']}) CLASS(*PENDING)")["tables"][0]["rows"] == [])
            close(crash_reader)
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
            if args.receive_messages:
                received_after_restart = row(command(operator, f"RCVMSG MSGQ(QSYS/FIXMSG) MSGKEY({typed_number})"))
                verify(f"RCVMSG preserves historical {state} origin after restart", received_after_restart["STATE"] == state and received_after_restart["FROM_JOB"] == typed_origin and received_after_restart["ATTENDED"] == ("YES" if args.consume_messages else "NO"))

        if args.job_sessions:
            recovered_job = row(command(sender, f"WRKJOB JOB({batch_number})"))
            verify("daemon restart preserves historical executor session without adoption", recovered_job["STATE"] == "Completed" and recovered_job["SESSION_ID"] == batch_session_id and recovered_job["SESSION_ID"] != restarted_session["job_id"])
            if args.job_waits:
                recovered_log = command(sender, f"DSPJOBLOG JOB({batch_number})")
                verify("completed command history survives restart unchanged", recovered_log["message"] == completed_log["message"])
                crashed_log = command(sender, f"DSPJOBLOG JOB({crashed_job})")
                verify("crashed job retains unresolved wait intent without invented result", "L400WAITMSG INTENT" in crashed_log["message"] and "L400WAITMSG CPF0000" not in crashed_log["message"])
                historical=wait_view(batch_number)
                interrupted=wait_view(crashed_job)
                verify("restart preserves completed wait without active adoption",historical["STATE"]=="ANSWERED" and historical["ACTIVE"]=="NO")
                verify("crashed active wait recovers interrupted without reexecution", interrupted["STATE"]=="INTERRUPTED" and interrupted["ACTIVE"]=="NO" and interrupted["SESSION_ID"]==crashed_wait["SESSION_ID"] and row(command(sender,f"WRKJOB JOB({crashed_job})"))["STATE"]=="Interrupted")
                verify("crash leaves durable inquiry pending without automatic response",row(command(operator,f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({crashed_wait['MSGKEY']})"))["STATE"]=="PENDING")
                ui("job-wait",crashed_job,"INTERRUPTED",uid=1001)
                ui("job-wait-denied",crashed_job,"INTERRUPTED",uid=65534)


        if args.batch_spool:
            for job_number, output in batch_spool_history:
                recovered_output=row(command(sender,f"WRKSPLF JOB({job_number})"))
                verify("restart retains delivered spool and original batch session",recovered_output["STATE"]=="Delivered" and recovered_output["SESSION_ID"]==output["SESSION_ID"] and recovered_output["NUMBER"]==output["NUMBER"])
                ui("job-spool",job_number,output["NUMBER"],uid=1001)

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

        if args.utf8_messages:
            raw = "SNDPGMMSG MSGF(QGPL/STATICMSG) MSGID(APP0003) TOMSGQ(QSYS/FIXMSG) KEY(utf8-native) ARG1('José') ARG2('東京 {1}')"
            verify("UTF8 restart retry preserves exact durable message", command(sender, raw)["tables"] == utf8_sent["tables"])
            record = row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({row(utf8_sent)['NUMBER']})"))
            verify("UTF8 rendered history survives runtime restart", record["TEXT"] == "Pedido José: 東京 {1}")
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
        if args.receipt_confirmation:
            fixture("restore-sender")
            fixture("restore-operator")
            receipt_raw = f"L400ACKMSG MSGQ(QSYS/FIXMSG) MSGKEY({number}) KEY(native-receipt)"
            pending_raw = f"L400ACKMSG MSGQ(QSYS/FIXMSG) MSGKEY({second}) KEY(pending-receipt)"
            before = run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout
            command(sender, receipt_raw, False)
            command(operator, pending_raw, False)
            verify("unauthorized and pending receipt attempts preserve snapshot", run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout == before)
            confirmed = command(operator, receipt_raw)
            verify("receipt returns explicit attended state", row(confirmed)["STATE"] == "ATTENDED")
            verify("receipt retry preserves confirmation", command(operator, receipt_raw)["tables"] == confirmed["tables"])
            command(operator, receipt_raw.replace("native-receipt", "conflicting-receipt"), False)
            attended_history = row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})"))
            verify("receipt preserves message response and source history", attended_history["ATTENDED"] == "YES" and attended_history["STATE"] == "ANSWERED" and attended_history["REPLY"] == "Proceed native job" and attended_history["FROM_JOB"] == sender_session["job_id"])
            verify("sender still receives own reply after receipt", row(command(sender, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})"))["REPLY"] == "Proceed native job")
            before = run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout
            fixture("read-only-operator")
            command(operator, receipt_raw, False)
            verify("receipt retry revalidates current delete authority", run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout == before)
            fixture("restore-operator")
            if args.program_probes:
                native = run("docker", "exec", "--user", "65534:65534", "-e", "L400_RUNTIME_SOCKET=/run/probe/runtime.sock", name, "/opt/native_cl_receipt")
                snapshot = json.loads(run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout)
                native_message = next(m for m in snapshot["inquiries"] if m["key"] == "PROGRAM-CL-RECEIPT")
                verify("compiled CL confirms its returned durable message through authenticated bridge", native.returncode == 0 and native_message["acknowledgement"]["actor"]["uid"] == 65534 and native_message["acknowledgement"]["key"] == "PROGRAM-CL-RECEIPT-ACK" and native_message["text"] == "CL receipt UTF8 José")
            info = row(command(sender, "SNDPGMMSG TOMSGQ(QSYS/FIXMSG) MSGTYPE(*INFO) KEY(receipt-ui-info) MSG('Receipt UI UTF8 José')"))["NUMBER"]
            ui("receipt-cancel", info, "Receipt UI UTF8 José")
            verify("receipt cancellation leaves history unattended", row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({info})"))["ATTENDED"] == "NO")
            fixture("read-only-operator")
            ui("receipt-denied", info, "Receipt UI UTF8 José")
            fixture("restore-operator")
            paused = paused_ui("receipt-revoked", info, "Receipt UI UTF8 José")
            fixture("revoke-operator")
            finish_ui(paused)
            fixture("restore-operator")
            ui("receipt", info, "Receipt UI UTF8 José")
            verify("native operator receipt preserves UTF8 body", row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({info})"))["ATTENDED"] == "YES")
            snapshot = json.loads(run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout)
            acknowledgement = next(m for m in snapshot["inquiries"] if m["number"] == int(number))["acknowledgement"]
            verify("receipt audit persists original authenticated UID and key", acknowledgement["actor"]["uid"] == 65534 and acknowledgement["key"] == "native-receipt")
            close(sender)
            close(operator)
            close(root)
            stop()
            start()
            sender, _ = client(1001)
            operator, _ = client(65534)
            root, _ = client(0)
            verify("receipt retry survives restart without adopting new actor job", command(operator, receipt_raw)["tables"] == confirmed["tables"] and row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})")) == attended_history)
            after = json.loads(run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout)
            verify("restart preserves original receipt audit", next(m for m in after["inquiries"] if m["number"] == int(number))["acknowledgement"] == acknowledgement)
        if args.administrative_removal:
            fixture("restore-operator")
            private_body = "Synthetic removal UTF8 José private payload"
            send_removed = f"SNDPGMMSG TOMSGQ(QSYS/FIXMSG) MSGTYPE(*INFO) KEY(removal-native-info) MSG('{private_body}')"
            removed_number = row(command(sender, send_removed))["NUMBER"]
            ack_removed = f"L400ACKMSG MSGQ(QSYS/FIXMSG) MSGKEY({removed_number}) KEY(removal-native-ack)"
            remove_raw = f"L400DLTMSG MSGQ(QSYS/FIXMSG) MSGKEY({removed_number}) KEY(removal-native-delete)"
            command(root, remove_raw, False)
            command(operator, ack_removed)
            before = run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout
            command(operator, remove_raw, False)
            ui("removal-cancel", removed_number, private_body)
            ui("removal-denied", removed_number, private_body)
            verify("unattended or unauthorized deletion and cancellation preserve history", run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout == before)
            fixture("admin-operator")
            paused = paused_ui("removal-revoked", removed_number, private_body)
            fixture("revoke-operator")
            finish_ui(paused)
            verify("removal revalidates read and administrative authority", run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout == before)
            fixture("admin-operator")
            removed = command(operator, remove_raw)
            verify("administrative removal returns explicit durable state", row(removed)["STATE"] == "REMOVED")
            content = run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout
            snapshot = json.loads(content)
            tombstone = next(m for m in snapshot["retired"] if m["number"] == int(removed_number))
            verify("removal replaces plaintext with original attendance and removal audit", private_body not in content and tombstone["acknowledgement"]["key"] == "removal-native-ack" and tombstone["removal"]["actor"]["uid"] == 65534 and tombstone["removal"]["key"] == "removal-native-delete")
            verify("send retry cannot resurrect removed content", row(command(sender, send_removed)) == {"NUMBER": removed_number, "STATE": "REMOVED"})
            command(sender, send_removed.replace(private_body, "Changed removed payload"), False)
            verify("attendance retry retains its original decision", row(command(operator, ack_removed))["STATE"] == "ATTENDED")
            command(operator, remove_raw.replace("removal-native-delete", "removal-conflict"), False)
            fixture("restore-operator")
            command(operator, remove_raw, False)
            fixture("admin-operator")
            ui_number = row(command(sender, "SNDPGMMSG TOMSGQ(QSYS/FIXMSG) MSGTYPE(*DIAG) KEY(removal-ui-diagnostic) MSG('Synthetic UI removal')"))["NUMBER"]
            command(operator, f"L400ACKMSG MSGQ(QSYS/FIXMSG) MSGKEY({ui_number}) KEY(removal-ui-ack)")
            ui("removal", ui_number, "Synthetic UI removal")
            inquiry = row(command(sender, "SNDPGMMSG TOMSGQ(QSYS/FIXMSG) MSGTYPE(*INQ) KEY(removal-inquiry) MSG('Synthetic inquiry for removal')"))["NUMBER"]
            reply_raw = f"SNDRPY MSGQ(QSYS/FIXMSG) MSGKEY({inquiry}) RPY('Synthetic removed reply') KEY(removal-reply)"
            command(operator, reply_raw)
            command(operator, f"L400ACKMSG MSGQ(QSYS/FIXMSG) MSGKEY({inquiry}) KEY(removal-inquiry-ack)")
            command(operator, f"L400DLTMSG MSGQ(QSYS/FIXMSG) MSGKEY({inquiry}) KEY(removal-inquiry-delete)")
            verify("exact reply retry retains decision without content resurrection", row(command(operator, reply_raw))["STATE"] == "ANSWERED")
            command(operator, reply_raw.replace("Synthetic removed reply", "Changed removed reply"), False)
            unavailable = command(sender, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({inquiry})", False)
            verify("removed reply fails visibly instead of fabricating delivery", "no longer available" in unavailable["message"])
            close(sender)
            close(operator)
            close(root)
            stop()
            start()
            sender, _ = client(1001)
            operator, _ = client(65534)
            root, _ = client(0)
            verify("removal retry survives runtime restart", command(operator, remove_raw)["tables"] == removed["tables"])
            after = json.loads(run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout)
            verify("restart preserves original removal actor and key", next(m for m in after["retired"] if m["number"] == int(removed_number)) == tombstone)
            if args.program_probes:
                native = run("docker", "exec", "--user", "0:0", "-e", "L400_RUNTIME_SOCKET=/run/probe/runtime.sock", name, "/opt/native_cl_removal")
                native_snapshot = json.loads(run("docker", "exec", name, "cat", "/data/.messages/state.json").stdout)
                native_decision = next(m for m in native_snapshot["retired"] if m["key"] == "PROGRAM-CL-REMOVAL")
                verify("compiled CL sends confirms and removes using authenticated bridges", native.returncode == 0 and native_decision["removal"]["actor"]["uid"] == 0 and native_decision["removal"]["key"] == "PROGRAM-CL-REMOVAL-DELETE" and "CL removal synthetic payload" not in json.dumps(native_snapshot))
            if args.retired_waits:
                key = batch_message["NUMBER"]
                command(operator, f"L400ACKMSG MSGQ(QSYS/FIXMSG) MSGKEY({key}) KEY(retired-batch-ack)")
                command(operator, f"L400DLTMSG MSGQ(QSYS/FIXMSG) MSGKEY({key}) KEY(retired-batch-delete)")
                durable_wait = run("docker", "exec", name, "cat", "/data/.messages/waits.json").stdout
                observation = row(command(sender, f"L400DSPWAIT JOB({batch_number})"))
                verify("retired batch wait exposes historical identity without active delivery or payload", observation["STATE"] == "HISTORY_REMOVED" and observation["ACTIVE"] == "NO" and observation["SESSION_ID"] == batch_session_id and observation["MSGKEY"] == key and "TEXT" not in observation and "REPLY" not in observation)
                ui("job-wait", batch_number, "HISTORY_REMOVED", uid=1001)
                command(operator, f"L400DSPWAIT JOB({batch_number})", False)
                fixture("revoke-sender")
                command(sender, f"L400DSPWAIT JOB({batch_number})", False)
                ui("job-wait-denied", batch_number, "", uid=1001)
                fixture("restore-sender")
                verify("revoked history queries never modify attempts", run("docker", "exec", name, "cat", "/data/.messages/waits.json").stdout == durable_wait)
                close(sender)
                close(operator)
                close(root)
                stop()
                start()
                sender, _ = client(1001)
                operator, _ = client(65534)
                root, _ = client(0)
                verify("runtime restart preserves removed wait observation without adopting a new session", row(command(sender, f"L400DSPWAIT JOB({batch_number})")) == observation and batch_job()["STATE"] == "Completed" and batch_job()["SESSION_ID"] == batch_session_id)
                verify("observation and restart preserve durable terminal attempt exactly", run("docker", "exec", name, "cat", "/data/.messages/waits.json").stdout == durable_wait)
                fixture("replace-queue-id")
                command(sender, f"L400DSPWAIT JOB({batch_number})", False)
                fixture("restore-queue-id")
                verify("queue identity replacement never rebinds historical wait", run("docker", "exec", name, "cat", "/data/.messages/waits.json").stdout == durable_wait)

            fixture("replace-queue-id")
            command(operator, remove_raw, False)
            fixture("restore-queue-id")
            fixture("restore-operator")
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
    try:
        main()
    except subprocess.CalledProcessError as error:
        # Preparation precedes the runtime evidence block. Preserve compiler
        # diagnostics in the controller log instead of losing captured output.
        if error.stdout:
            print(error.stdout, file=sys.stderr)
        if error.stderr:
            print(error.stderr, file=sys.stderr)
        raise
