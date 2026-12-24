#!/usr/bin/env python3
"""Authenticated current NSS user filter with real jobs and no foreign UID process."""
import argparse
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import pwd
import subprocess
import tempfile
import time

from command_schema import command_schema, stale_command_schema
from test_runtime_database import Session


def quote(value):
    return "'" + value.replace("'", "''") + "'"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence")
    binaries = args.bin_dir.resolve()
    env = dict(os.environ)
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        env.pop(key, None)
    report = {"result": "FAIL", "scope": "Private same-UID runtime, actual NSS selectors and own queued/terminal native jobs, CLI/CL/catalog/restart; selecting another existing NSS name runs no other UID and proves no foreign-host-UID/full/cgroup/PG/ISO acceptance", "checks": [], "commands": [], "binaries_sha256": {name: hashlib.sha256((binaries / name).read_bytes()).hexdigest() for name in ["l400-runtime", "l400cmd", "clc", "c400c", "libl400.a"]}}
    child = session = None

    def check(label, passed):
        report["checks"].append({"label": label, "status": "PASS" if passed else "FAIL"})
        if not passed:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-named-jobs-")))
            root, endpoint, log = directory / "root", directory / "runtime.sock", directory / "runtime.log"
            subprocess.run([str(binaries / "l400-bootstrap"), "--root", str(root), "--quiet"], env=env, capture_output=True, check=True)
            root.chmod(0o700)
            command_object = root / "QSYS/WRKUSRJOB"
            original_id = os.getxattr(command_object, "user.l400.id")
            subprocess.run([str(binaries / "l400-bootstrap"), "--root", str(root), "--quiet"], env=env, capture_output=True, check=True)
            parameters = os.getxattr(command_object, "user.l400.cmd.params").decode()
            check("cold bootstrap catalogs promptable WRKUSRJOB and preserves its ID on repeat", os.getxattr(command_object, "user.l400.id") == original_id and os.getxattr(command_object, "user.l400.objtype") == b"*CMD" and os.getxattr(command_object, "user.l400.cmd.schema") == command_schema() and parameters.startswith("USER:NAME:optional:") and parameters.endswith(":*CURRENT"))
            config = directory / "toolchain.json"
            config.write_text(json.dumps({"library_directory": str(binaries), "c": str(binaries / "c400c"), "cl": str(binaries / "clc")}))
            config.chmod(0o600)

            def stop():
                nonlocal session, child
                if session:
                    session.close()
                    session = None
                if child:
                    child.terminate()
                    try:
                        child.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        child.kill()
                        child.wait(timeout=5)
                    child = None

            cleanup.callback(stop)

            def start():
                nonlocal session, child
                with log.open("a") as stream:
                    child = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(endpoint), "--toolchain-config", str(config)], env=env, stdout=stream, stderr=stream)
                deadline = time.monotonic() + 10
                while session is None:
                    if child.poll() is not None or time.monotonic() > deadline:
                        raise RuntimeError(log.read_text())
                    try:
                        session = Session(endpoint)
                    except (ConnectionRefusedError, FileNotFoundError):
                        time.sleep(.01)

            def call(command, *arguments, success=True):
                response = session.call(command, *arguments, succeeds=success, structured=True)
                report["commands"].append({"command": command, "arguments": arguments, "response": response})
                return response

            def jobs(*arguments):
                table = call("WRKUSRJOB", *arguments)["tables"][0]
                return [dict(zip(table["columns"], row)) for row in table["rows"]]

            def state():
                return json.loads((root / ".scheduler/state.json").read_text())

            def compile_member(member, source, kind="CLP"):
                call("ADDPFM", "FILE(QGPL/USERSRC)", f"MBR({member})", f"SRCTYPE({kind})")
                revision = call("L400SRC", "OP(READ)", "FILE(QGPL/USERSRC)", f"MBR({member})")["tables"][0]["rows"][0][1]
                call("L400SRC", "OP(WRITE)", "FILE(QGPL/USERSRC)", f"MBR({member})", f"CONTENT({quote(source)})", f"REVISION({revision})")
                call("CRTPGM" if kind == "C" else "CRTCLPGM", f"PGM(QGPL/{member})", "SRCFILE(QGPL/USERSRC)", f"SRCMBR({member})")

            start()
            profile = pwd.getpwuid(os.getuid()).pw_name.upper()
            other = next((p.pw_name.upper() for p in pwd.getpwall() if p.pw_uid != os.getuid() and p.pw_name.upper() in ["ROOT", "NOBODY"]), None)
            check("actual socket peer binds current NSS UID and profile", session.info["uid"] == os.getuid() and session.info["profile"] == profile)
            check("new user view starts empty with default and named selectors", jobs() == jobs(f"USER({profile.lower()})") == [])
            check("DSPCMD and WRKCMD expose the shared command catalog", "WRKUSRJOB" in call("DSPCMD", "CMD(WRKUSRJOB)")["message"] and "WRKUSRJOB" in call("WRKCMD", "CMD(WRKUSRJOB)")["message"])
            details = call("DSPCMD", "CMD(QSYS/WRKUSRJOB)")
            schema_text = command_schema().decode("ascii")
            check("structured command definition exposes current typed USER default", details["tables"][0]["rows"][0][3] == schema_text and details["tables"][1]["rows"][0][:3] == ["USER", "NAME", "false"] and details["tables"][1]["rows"][0][4] == "*CURRENT")
            complete_catalog = call("WRKCMD")["tables"][0]["rows"]
            check("whole compiled catalog is bounded and contains unique authorized current definitions", len(complete_catalog) > 100 and len({row[1] for row in complete_catalog}) == len(complete_catalog) and all(row[0] == "QSYS" and row[2] and row[3] == schema_text for row in complete_catalog))
            listed = call("WRKCMD", "CMD(WRKUSR*)", "STATUS(L2)")
            check("prefix and level filters select only current authorized user commands",
                  sorted(row[1] for row in listed["tables"][0]["rows"]) == ["WRKUSRJOB", "WRKUSRPRF"]
                  and call("WRKCMD", "CMD(WRKUSRJOB)", "AUTH(*CHANGE)")["tables"][0]["rows"] == [])
            for command, arguments in [("DSPCMD", ["CMD(QGPL/WRKUSRJOB)"]), ("WRKCMD", ["CMD(*WRK)"]), ("WRKCMD", ["CMD(WRK*)", "STATUS(UNKNOWN)"]), ("DSPCMD", ["CMD(WRKUSRJOB)", "CMD(CALL)"])]:
                check("invalid catalog selector fails explicitly: " + " ".join(arguments), call(command, *arguments, success=False)["code"] != "CPF0000")
            with stale_command_schema(command_object, b"999"):
                check("stale command metadata fails detail and whole list without partial rows", call("DSPCMD", "CMD(WRKUSRJOB)", success=False).get("tables", []) == [] and call("WRKCMD", "CMD(WRKUSR*)", success=False).get("tables", []) == [])
            call("HLDJOBQ", "JOBQ(QBATCH)")
            call("CRTSRCPF", "FILE(QGPL/USERSRC)")
            compile_member("QUICK", '#include <stdio.h>\n#include <unistd.h>\nint main(void){printf("USER_JOB_EXEC_UID=%lu\\n",(unsigned long)getuid());return 0;}\n', "C")
            numbers = {call("SBMJOB", f"CMD(CALL PGM(QGPL/QUICK))", f"JOB(USR{index})")["message"].split()[1] for index in [1, 2]}
            queued = jobs()
            check("held real native jobs retain own durable UID and distinct numbers", {row["NUMBER"] for row in queued} == numbers and all(row["UID"] == str(os.getuid()) and row["STATE"] == "Queued" for row in queued))
            check("default current all and canonical named selectors agree for own authorized jobs", jobs("USER(*CURRENT)") == jobs("USER(*ALL)") == jobs(f"USER({profile})") == jobs(f"USER({profile.lower()})") == queued)
            if other is None:
                report["other_nss_selector"] = {"status": "NOT_EXECUTED", "reason": "No other ROOT/NOBODY NSS account; no account created"}
            else:
                check("another existing NSS account selects no fabricated foreign job", jobs(f"USER({other})") == [])
            before = state()
            for arguments in [("USER(*UNKNOWN)",), ("USER(../ROOT)",), ("USER(ABSENTACCOUNTL400FIXTURE)",), ("USER(*ALL)", "USER(*CURRENT)"), ("USER(*ALL)", "PID(1)")]:
                response = call("WRKUSRJOB", *arguments, success=False)
                check("invalid or unsupported selector preserves durable jobs: " + " ".join(arguments), response["code"] != "CPF0000" and state() == before)
            cli_env = dict(env, L400_RUNTIME_SOCKET=str(endpoint), L400_ROOT=str(root), L400_PROFILE="ROOT", USER="ROOT", LOGNAME="ROOT")
            done = subprocess.run([str(binaries / "l400cmd"), "WRKUSRJOB", f"USER({profile.lower()})"], env=cli_env, capture_output=True, text=True, timeout=5)
            report["commands"].append({"cli": "configured", "exit": done.returncode, "stdout": done.stdout, "stderr": done.stderr})
            check("native CLI uses authenticated named selection despite forged environment names", done.returncode == 0 and all(f"USR{index}" in done.stdout for index in [1, 2]) and state() == before)
            done = subprocess.run([str(binaries / "l400cmd"), "DSPCMD", "CMD(WRKUSRJOB)"], env=cli_env, capture_output=True, text=True, timeout=5)
            report["commands"].append({"cli": "authenticated command metadata", "exit": done.returncode, "stdout": done.stdout, "stderr": done.stderr})
            check("native CLI renders the same authenticated parameter help", done.returncode == 0 and "WRKUSRJOB" in done.stdout and "USER" in done.stdout and "*CURRENT" in done.stdout)
            done = subprocess.run([str(binaries / "l400cmd"), "WRKUSRJOB", "USER(*ALL)"], env=env, capture_output=True, text=True, timeout=5)
            report["commands"].append({"cli": "no endpoint", "exit": done.returncode, "stdout": done.stdout, "stderr": done.stderr})
            check("unconfigured CLI fails explicitly without legacy PID or cgroup fallback", done.returncode == 1 and "requires L400_RUNTIME_SOCKET" in done.stderr and state() == before)
            compile_member("USRLIST", f"PGM\nWRKUSRJOB USER({profile.lower()})\nENDPGM\n")
            result = call("CALL", "PGM(QGPL/USRLIST)")
            check("CL compiled from cataloged source lists current named durable jobs", all(f"USR{index}" in result["message"] for index in [1, 2]))
            compile_member("USRFAIL", "PGM\nWRKUSRJOB USER(ABSENTACCOUNTL400FIXTURE)\nMONMSG MSGID(CPF0001) EXEC(SNDPGMMSG MSG('USER_REJECTED'))\nENDPGM\n")
            check("CL observes selector failure through existing CPF monitor", "USER_REJECTED" in call("CALL", "PGM(QGPL/USRFAIL)")["message"])
            compile_member("USRHELP", "PGM\nDSPCMD CMD(WRKUSRJOB)\nWRKCMD CMD(WRKUSR*) STATUS(L2)\nENDPGM\n")
            result = call("CALL", "PGM(QGPL/USRHELP)")
            check("CL reaches readonly command definitions through existing authenticated channel", all(value in result["message"] for value in ["WRKUSRJOB", "USER", "*CURRENT"]))
            call("RLSJOBQ", "JOBQ(QBATCH)")
            deadline = time.monotonic() + 8
            while True:
                completed = jobs(f"USER({profile})")
                if all(row["STATE"] == "Completed" for row in completed):
                    break
                if time.monotonic() > deadline:
                    raise TimeoutError("native own jobs did not complete")
                time.sleep(.05)
            check("same named selection retains completed jobs while active view empties", {row["NUMBER"] for row in completed} == numbers and all(row["RESULT"] == "Exit(0)" for row in completed) and call("WRKACTJOB")["tables"][0]["rows"] == [])
            saved = state()
            stop()
            start()
            check("restart retains named UID selection terminal outcomes and next number", jobs(f"USER({profile.lower()})") == completed and state()["next_number"] == saved["next_number"])
            check("restart preserves catalog identity and metadata version", os.getxattr(command_object, "user.l400.id") == original_id and os.getxattr(command_object, "user.l400.cmd.schema") == command_schema())
            stop()
            report["runtime_log"] = log.read_text(errors="replace")
            report["source_sha256"] = hashlib.sha256((Path(__file__).read_bytes())).hexdigest()
        report["result"] = "PASS"
    except Exception as error:
        report["error"] = repr(error)
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + "\n")
    if report["result"] != "PASS":
        raise SystemExit(report.get("error", "FAIL"))


if __name__ == "__main__":
    main()
