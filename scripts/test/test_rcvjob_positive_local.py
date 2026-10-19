#!/usr/bin/env python3
"""Positive native interrupted-job reconciliation after an owned runtime crash."""
import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import signal
import shutil
import stat
import time
from local_runtime_fixture import PrivateRuntime


C_SOURCE = r'''#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
extern uint32_t l400_command_buffer(const unsigned char *,uint32_t);
int main(int argc,char **argv) {
 if(argc!=2 || (strcmp(argv[1],"CRASH") && strcmp(argv[1],"PENDING")))return 10;
 int crash=!strcmp(argv[1],"CRASH");
 char command[256];int n=snprintf(command,sizeof(command),"SNDDTAQ DTAQ(QGPL/RCVEFFECT) KEYHEX(%s) DATAHEX(%s)",crash?"01":"02",crash?"aa":"bb");
 if(n<0 || (size_t)n>=sizeof(command) || l400_command_buffer((const unsigned char*)command,(uint32_t)n))return 11;
 printf("OWNED_RECOVERY_BEGIN mode=%s uid=%lu pid=%ld\n",argv[1],(unsigned long)getuid(),(long)getpid());fflush(stdout);
 if(crash){struct timespec left={.tv_sec=20,.tv_nsec=0},remaining;
 while(nanosleep(&left,&remaining)){if(errno!=EINTR)return 12;left=remaining;}}
 puts("OWNED_RECOVERY_END");return 0;
}'''


def proc(pid):
    try:
        text = Path(f"/proc/{pid}/stat").read_text()
        values = text[text.rfind(")") + 1:].split()
        status = dict(line.split(":", 1) for line in Path(f"/proc/{pid}/status").read_text().splitlines())
        return {"pid": pid, "state": values[0], "parent": int(values[1]), "start_ticks": int(values[19]), "uid": int(status["Uid"].split()[0]), "boot_id": Path("/proc/sys/kernel/random/boot_id").read_text().strip()}
    except FileNotFoundError:
        return None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence")
    binaries = args.bin_dir.resolve()
    report = {"result": "FAIL", "scope": "Actual same-UID C/SBMJOB/keyed DTAQ, owned runtime SIGKILL and tracked child reap, reviewed RCVJOB acknowledgment and queued dispatch. No foreign UID, real external delivery, host security/credentials, cgroups/full/ARM64, PG/ISO/powerloss/reboot acceptance", "checks": [], "source": C_SOURCE, "observations": {}}

    def check(label, passed):
        report["checks"].append({"label": label, "status": "PASS" if passed else "FAIL"})
        if not passed:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    def row(response):
        table = response["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    def until(predicate, name, seconds=8):
        end = time.monotonic() + seconds
        while True:
            value = predicate()
            if value:
                return value
            if time.monotonic() > end:
                raise TimeoutError(name)
            time.sleep(.02)

    libc = ctypes.CDLL(None, use_errno=True)
    libc.prctl.argtypes = [ctypes.c_int, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_ulong]
    libc.prctl.restype = ctypes.c_int

    def prctl(option, value):
        if libc.prctl(option, value, 0, 0, 0) != 0:
            code = ctypes.get_errno()
            raise OSError(code, os.strerror(code))

    saved_flag = ctypes.c_int()
    flag_changed = False
    tracked = None
    pidfd = None
    call_temporary = None
    daemon_crashed = False
    runtime = PrivateRuntime(binaries)

    def reap(cleanup=False):
        nonlocal tracked
        if tracked is None:
            return
        pid = tracked["pid"]
        deadline = time.monotonic() + 5
        signaled = False
        while True:
            try:
                reaped, status = os.waitpid(pid, os.WNOHANG)
            except ChildProcessError:
                if proc(pid) is None:
                    if cleanup:
                        report["observations"]["normal_cleanup_reap"] = {"pid": pid, "scope": "Runtime stopped normally and reaped its child; no harness-adopted crash receipt"}
                        tracked = None
                        return
                    raise AssertionError("Tracked native child absent without owned reap receipt")
                raise
            if reaped:
                report["observations"]["child_reap"] = {"pid": reaped, "status": status, "exitcode": os.waitstatus_to_exitcode(status), "cleanup": cleanup}
                tracked = None
                return
            current = proc(pid)
            if current is not None and (current["uid"], current["start_ticks"], current["boot_id"]) != (tracked["uid"], tracked["start_ticks"], tracked["boot_id"]):
                raise AssertionError("Tracked process identity changed; no signal permitted")
            if cleanup and not signaled and current is not None and current["state"] != "Z":
                if current["parent"] != os.getpid():
                    raise AssertionError("Cleanup signal refused for non-adopted child")
                if pidfd is not None:
                    signal.pidfd_send_signal(pidfd, signal.SIGKILL)
                else:
                    # An unreaped child cannot have its PID reused by another task.
                    os.kill(pid, signal.SIGKILL)
                signaled = True
            if time.monotonic() > deadline:
                raise TimeoutError("Owned native descendant reap; no unrelated process signaled")
            time.sleep(.01)

    try:
        # Constants verified against existing /usr/include/linux/prctl.h.
        prctl(37, ctypes.addressof(saved_flag))
        prctl(36, 1)
        flag_changed = True
        observed_flag = ctypes.c_int()
        prctl(37, ctypes.addressof(observed_flag))
        report["subreaper"] = {"test_process_pid": os.getpid(), "before": saved_flag.value, "during": observed_flag.value, "scope": "This disposable test process only; no host policy, namespace, identity or access change"}
        check("fixture owns orphan-reaping lifecycle without host configuration", observed_flag.value == 1)
        with runtime:
            check("private service authenticates actual UID", runtime.session.info["uid"] == os.getuid())
            runtime.call("CHGJOBQ", "JOBQ(QBATCH)", "MAXACT(1)")
            runtime.call("CRTDTAQ", "DTAQ(QGPL/RCVEFFECT)", "SEQ(*KEYED)", "KEYLEN(1)")
            runtime.compile_member("RCVWORK", C_SOURCE, "C")

            def state():
                return runtime.state()

            def job(number):
                return state()["jobs"][number]

            def binding(number):
                records = json.loads((runtime.root / ".scheduler/sessions.json").read_text())["bindings"]
                return next(value for value in records if str(value["number"]) == number)

            def count(key):
                return int(row(runtime.call("DSPDTAQ", "DTAQ(QGPL/RCVEFFECT)", f"KEYHEX({key})"))["COUNT"])

            def peek(key):
                return row(runtime.call("RCVDTAQ", "DTAQ(QGPL/RCVEFFECT)", f"KEYHEX({key})", "PEEK(*YES)", "RCVFMT(*HEX)", "MAXLEN(1)"))

            first = runtime.call("SBMJOB", "CMD(CALL PGM(QGPL/RCVWORK) PARM(CRASH))", "JOB(CRASHED)")["message"].split()[1]
            until(lambda: job(first)["state"] == "Running" and job(first)["process"] and count("01") == 1, "actual running C and durable initial effect")
            initial = job(first)
            tracked = proc(initial["process"]["pid"])
            check("running native PID UID boot and start ticks match durable identity", tracked is not None and tracked["uid"] == os.getuid() and tracked["state"] not in ["Z", "X"] and all(tracked[k] == initial["process"][k] for k in ["pid", "boot_id", "start_ticks"]))
            if hasattr(os, "pidfd_open") and hasattr(signal, "pidfd_send_signal"):
                pidfd = os.pidfd_open(tracked["pid"])
            report["observations"]["initial_process"] = tracked.copy()
            second = runtime.call("SBMJOB", "CMD(CALL PGM(QGPL/RCVWORK) PARM(PENDING))", "JOB(AFTERACK)")["message"].split()[1]
            check("MAXACT1 leaves second actual job queued before crash", job(second)["state"] == "Queued" and count("02") == 0)
            effect = peek("01")
            check("retained durable effect reviewed before own runtime crash", effect["DATA_HEX"] == "aa" and count("01") == 1)
            output_path = Path(os.readlink(f"/proc/{tracked['pid']}/fd/1"))
            expected_output = runtime.root / ".scheduler/logs" / f"{first}.{binding(first)['session']}.native-output"
            info = output_path.lstat()
            flags = int(dict(line.split(":", 1) for line in Path(f"/proc/{tracked['pid']}/fdinfo/1").read_text().splitlines())["flags"], 8)
            check("primary C stdout is the private bound synchronous durable job file", output_path == expected_output and stat.S_ISREG(info.st_mode) and info.st_uid == os.getuid() and info.st_mode & 0o777 == 0o600 and info.st_nlink == 1 and flags & os.O_DSYNC and flags & os.O_APPEND)
            parent = Path(os.readlink(f"/proc/{tracked['pid']}/cwd")).parent
            meta = parent.lstat()
            if parent.parent != Path("/tmp") or not parent.name.startswith("l400-call-") or not stat.S_ISDIR(meta.st_mode) or meta.st_uid != os.getuid():
                raise AssertionError("Tracked working directory is not the fixture's private CALL work")
            call_temporary = {"path": parent, "device": meta.st_dev, "inode": meta.st_ino}
            def output_text():
                with output_path.open("rb") as stream:
                    value = stream.read(4097)
                if len(value) > 4096:
                    raise AssertionError("Synthetic output exceeds fixture bound")
                return value.decode()
            until(lambda: "OWNED_RECOVERY_BEGIN" in output_text(), "tracked C post-effect stdout")
            raw_output = output_text()
            report["observations"]["private_native_output_before_crash"] = {"path": str(output_path), "text": raw_output, "sha256": hashlib.sha256(raw_output.encode()).hexdigest()}
            check("durable native output confirms post-effect live C loop", f"uid={os.getuid()} pid={tracked['pid']}" in raw_output and "mode=CRASH" in raw_output and "OWNED_RECOVERY_END" not in raw_output)
            log = runtime.call("DSPJOBLOG", f"JOB({first})")["message"]
            check("durable live job history records actual CALL and successful DTAQ command", "CALL INTENT" in log and "SNDDTAQ CPF0000" in log)
            check("DSPJOBLOG shows live native bytes before CALL returns without final settlement", raw_output.strip() in log and "job ACTIVE" in log and "OWNED_RECOVERY_END" not in log)
            before = state()
            original_binding = binding(first)
            report["observations"]["initial_binding"] = original_binding
            daemon = runtime.child
            daemon_observation = proc(daemon.pid)
            runtime.session.close()
            runtime.session = None
            daemon.kill()
            daemon.wait(timeout=5)
            runtime.child = None
            daemon_crashed = True
            report["observations"]["daemon_crash"] = {"identity": daemon_observation, "returncode": daemon.returncode, "owned_popen": True}
            check("only owned private runtime receives intentional SIGKILL", daemon.returncode == -signal.SIGKILL)
            reap()
            check("kernel parent-death signal terminates tracked C and harness reaps it", report["observations"]["child_reap"]["exitcode"] == -signal.SIGKILL and proc(initial["process"]["pid"]) is None)
            runtime.start()
            recovered = job(first)
            report["observations"]["after_restart"] = recovered
            check("restart preserves attempt number and identity as Interrupted without invented exit", recovered["number"] == initial["number"] and recovered["process"] == initial["process"] and recovered["state"] == "Interrupted" and recovered["result"] == "Interrupted")
            check("original binding remains pinned across daemon crash", binding(first) == original_binding and recovered["binding"] == before["jobs"][first]["binding"])
            interrupted_log = runtime.call("DSPJOBLOG", f"JOB({first})")["message"]
            check("native stdout survives actual daemon SIGKILL and restart with Interrupted state", raw_output.strip() in interrupted_log and "job INTERRUPTED" in interrupted_log and "OWNED_RECOVERY_END" not in interrupted_log and output_path.stat().st_ino == info.st_ino)
            report["observations"]["native_output_after_crash"] = {"text": output_text(), "inode": output_path.stat().st_ino, "mode": output_path.stat().st_mode & 0o777}
            check("unreconciled attempt blocks queued dispatch and never replays initial effect", job(second)["state"] == "Queued" and count("01") == 1 and count("02") == 0)
            stable = state()
            runtime.call("RCVJOB", f"JOB({first})", success=False)
            check("missing confirmation cannot mutate recovery state", state() == stable)
            prompt = runtime.prompted("RCVJOB", JOB=first)
            runtime.call("RCVJOB", *prompt, success=False)
            check("runtime prompt defaults to explicit NO and preserves state", prompt == [f"JOB({first})", "CONFIRM(*NO)"] and state() == stable)
            review = peek("01")
            check("operator review sees exact retained pre-crash effect and original sequence", review == effect and count("01") == 1)
            acknowledged = runtime.call("RCVJOB", *runtime.prompted("RCVJOB", JOB=first, CONFIRM="*YES"))
            expected = dict(recovered, result="InterruptedAcknowledged")
            check("positive explicit acknowledgment changes only interrupted result, never requeues it", acknowledged["code"] == "CPF0000" and job(first) == expected)
            until(lambda: job(second)["state"] == "Completed", "queued job dispatch after reviewed acknowledgment")
            check("queued real C executes once after reconciliation", job(second)["result"] == {"Exit": 0} and count("02") == 1 and count("01") == 1)
            terminal = state()
            runtime.call("RCVJOB", f"JOB({first})", "CONFIRM(*YES)", success=False)
            check("already acknowledged attempt is not silently reconciled or replayed again", state() == terminal)
            history = runtime.call("DSPJOBLOG", f"JOB({first})")["message"]
            check("interrupted durable command history remains inspectable without inferred completion", "CALL INTENT" in history and "SNDDTAQ CPF0000" in history and "OWNED_RECOVERY_END" not in history)
            check("acknowledged interrupted log retains raw stdout and recorded result", raw_output.strip() in history and "InterruptedAcknowledged" in history and "Final result not yet recorded" not in history)
            report["resolved_original_gaps"] = [{"test": "F05 primary native batch stdout in DSPJOBLOG across abrupt daemon death", "status": "PASS", "prior_FAIL": "evidence/rcvjob-positive-local-20261019/rcvjob-native-v2.json", "scope": "Single primary CALL stream, actual same-UID SIGKILL fixture; no powerloss/security-audit/general retention claim"}]
            runtime.stop()
            runtime.start()
            check("second restart preserves acknowledgment terminal result and no replay", job(first) == expected and job(second)["result"] == {"Exit": 0} and count("01") == 1 and count("02") == 1)
            runtime.compile_member("OUTLEAF", '#include <stdio.h>\nint main(void){puts("DURABLE_LEAF");return 0;}\n', "C")
            runtime.compile_member("OUTPARENT", "PGM\nCALL PGM(QGPL/OUTLEAF)\nSNDPGMMSG MSG('DURABLE_PARENT_DONE')\nENDPGM\n")
            nested = runtime.call("SBMJOB", "CMD(CALL PGM(QGPL/OUTPARENT))", "JOB(NESTEDOUT)")["message"].split()[1]
            until(lambda: job(nested)["state"] == "Completed", "nested C/CL stdout completion", seconds=15)
            shown = runtime.call("DSPJOBLOG", f"JOB({nested})")["message"]
            check("normal nested C/CL final output has no duplicate native stream", shown.count("DURABLE_LEAF") == 1 and shown.count("DURABLE_PARENT_DONE") == 1 and "CALL CPF0000" in shown)
            nested_files = list((runtime.root / ".scheduler/logs").glob(f"{nested}.*.native-output"))
            check("nested CALLs create one primary durable file per batch attempt", len(nested_files) == 1 and nested_files[0].read_text().count("DURABLE_LEAF") == 1)
            large = '#include <stdio.h>\n#include <string.h>\nint main(void){char b[4096];memset(b,120,sizeof(b));for(int i=0;i<50;i++)if(fwrite(b,1,sizeof(b),stdout)!=sizeof(b))return 2;puts("DURABLE_LIMIT_END");return 0;}\n'
            runtime.compile_member("OUTLIMIT", large, "C")
            limited = runtime.call("SBMJOB", "CMD(CALL PGM(QGPL/OUTLIMIT))", "JOB(BOUNDEDOUT)")["message"].split()[1]
            until(lambda: job(limited)["state"] == "Completed", "bounded native stdout completion", seconds=15)
            shown = runtime.call("DSPJOBLOG", f"JOB({limited})")["message"]
            check("completed output view keeps existing 128KiB prefix and explicit truncation", "[Program output truncated]" in shown and "DURABLE_LIMIT_END" not in shown and len(shown.encode()) < 256 * 1024)
            raw_large = next((runtime.root / ".scheduler/logs").glob(f"{limited}.*.native-output"))
            check("bounded child file preserves bytes beyond response prefix without changing FSIZE policy", raw_large.stat().st_size > 200 * 1024 and raw_large.stat().st_size < 8 * 1024 * 1024 and raw_large.read_bytes().endswith(b"DURABLE_LIMIT_END\n"))
            report["observations"]["normal_output_jobs"] = {"nested": nested, "limited": limited, "large_bytes": raw_large.stat().st_size}
            report["observations"]["numbers"] = {"interrupted": first, "pending": second}
            report["observations"]["reviewed_effect"] = effect
            report["result"] = "PASS"
    except Exception as error:
        report["error"] = repr(error)
        raise
    finally:
        try:
            if tracked is not None:
                reap(cleanup=True)
        except Exception as error:
            report["cleanup_error"] = repr(error)
            report["result"] = "FAIL"
        if call_temporary is not None:
            try:
                parent = call_temporary["path"]
                try:
                    meta = parent.lstat()
                except FileNotFoundError:
                    report["observations"]["call_temp_cleanup"] = "Normal runtime cleanup already removed owned temporary output"
                else:
                    if (meta.st_dev, meta.st_ino, meta.st_uid) != (call_temporary["device"], call_temporary["inode"], os.getuid()) or not stat.S_ISDIR(meta.st_mode):
                        raise AssertionError("Owned temporary CALL identity changed; cleanup refused")
                    if (parent / "output").exists():
                        raise AssertionError("Primary batch unexpectedly left temporary stdout; cleanup refused")
                    report["observations"]["closed_native_output"] = {"evidence": "native_output_after_crash", "actual_daemon_crash": daemon_crashed, "stdout_path": "Bound durable job file; only temporary work directory is cleaned here"}
                    shutil.rmtree(parent)
                    report["observations"]["call_temp_cleanup"] = "Exactly tracked closed synthetic CALL work directory removed; stdout preserved in job/evidence"
            except Exception as error:
                report["call_temp_cleanup_error"] = repr(error)
                report["result"] = "FAIL"
        if pidfd is not None:
            os.close(pidfd)
        if flag_changed:
            try:
                prctl(36, saved_flag.value)
                restored = ctypes.c_int()
                prctl(37, ctypes.addressof(restored))
                report["subreaper"]["after"] = restored.value
                if restored.value != saved_flag.value:
                    raise AssertionError("Own test-process flag was not restored")
            except Exception as error:
                report["subreaper_restore_error"] = repr(error)
                report["result"] = "FAIL"
        report["commands"] = runtime.calls
        report["runtime_log"] = runtime.runtime_log
        report["binaries_sha256"] = {name: hashlib.sha256((binaries / name).read_bytes()).hexdigest() for name in ["l400-runtime", "l400cmd", "clc", "c400c", "libl400.a"]}
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + "\n")
    if report["result"] != "PASS":
        raise SystemExit(1)


if __name__ == "__main__":
    main()
