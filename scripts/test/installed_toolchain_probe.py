"""Authenticated editor RPC and actual installed compilers, in a disposable catalog."""
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile

from order_report_probe import records, rows
from test_runtime_database import Session


def source(session, member, kind, text, *, replace=False, file="DEVSRC"):
    spec = (f"FILE(QGPL/{file})", f"MBR({member})")
    if not replace:
        session.call("ADDPFM", *spec, f"SRCTYPE({kind})")
    revision = session.call("L400SRC", "OP(READ)", *spec, structured=True)["tables"][0]["rows"][0][1]
    value = "CONTENT('" + text.replace("'", "''") + "')"
    session.call("L400SRC", "OP(WRITE)", *spec, value, f"REVISION({revision})")
    session.call("L400SRC", "OP(WRITE)", *spec, value, f"REVISION({revision})", succeeds=False)


def inspect_call(session, program, args, lines, keys, *, before_reply=None):
    """Read one bounded display operation in the owning authenticated job."""
    def receive():
        length, = struct.unpack("!I", session.receive(4))
        if not 0 < length <= 1024**2:
            raise AssertionError("Invalid debugger frame length")
        return json.loads(session.receive(length))

    handoff = session.call("CALL", program, args, "DSPMODE(*CHANNEL)", f"BRKPT({lines})",
                           structured=True)
    job = session.info["job_id"]
    version, operation = handoff["tables"][0]["rows"][0]
    if (handoff["message"] != "L400DSPF1_HANDOFF" or version != "1"
            or handoff["session"]["job_id"] != job):
        raise AssertionError("Expected an exclusive display handoff")
    route = dict(protocol="L400DSP1", job=job, operation=int(operation))
    frames = []
    for index in range(len(keys) + 1):
        message = receive()
        body = message.pop("message")
        closed = body["type"] == "closed"
        if message != dict(route, sequence=index if closed else index + 1):
            raise AssertionError("Mismatched owner, operation or sequence")
        if closed:
            result = receive()
            if index != len(keys) or result["session"]["job_id"] != job:
                raise AssertionError("Unexpected end of debugger handoff")
            return frames, body["body"], result
        image = body["body"]
        if (body["type"] != "present" or index == len(keys) or image["regions"]
                or len(image["lines"]) != 24 or any(len(row) != 80 for row in image["lines"])
                or "Native RPG Debug" not in image["lines"][0] or job not in image["lines"][1]):
            raise AssertionError("Unexpected native inspection frame")
        frames.append(image)
        if before_reply:
            before_reply()
        message["message"] = dict(type="input", body=dict(kind="function", value=keys[index]))
        data = json.dumps(message).encode()
        session.socket.sendall(struct.pack("!I", len(data)) + data)
    raise AssertionError("Missing debugger close")


def inspect_native(caller, editor, member, args, text, expected, check):
    program, params = f"PGM(QGPL/{member})", f"PARM({args})"
    if member == "FREE":
        frames, status, result = inspect_call(caller, program, params, "16", [1, 6, 5, 5])
        check("native step enters the procedure with a typed live value and an exact breakpoint",
              not frames[0]["help"] and "F6 runs one statement" in frames[1]["help"]
              and "AMOUNT" in frames[2]["lines"][2] and "15 " in frames[2]["lines"][6]
              and "16 " in frames[3]["lines"][6] and "Breakpoint YES" in frames[3]["lines"][3]
              and any("WORK.NET" in r and "PACKED(24,2)" in r and "37.50" in r
                      for r in frames[3]["lines"])
              and status == "accepted" and result["code"] == "CPF0000" and expected in result["message"])
    else:
        frames, status, result = inspect_call(caller, program, params, "*ENTRY", [6, 9, 5, 9, 5])
        check("fixed-column loop returns to the physical breakpoint and removes it",
              "00007C" in frames[1]["lines"][6] and "Breakpoint YES" in frames[2]["lines"][3]
              and "00007C" in frames[3]["lines"][6] and "Breakpoint NO" in frames[4]["lines"][3]
              and status == "accepted" and result["code"] == "CPF0000" and expected in result["message"])
    frames, status, result = inspect_call(caller, program, params, "*ENTRY", [12])
    check(member + " cancellation returns control without a result",
          status == "accepted" and result["code"] == "CPF0001" and "TOTAL=" not in result["message"])
    for value in ("1", "6 6", "0", "65537"):
        caller.call("CALL", program, params, "DSPMODE(*CHANNEL)", f"BRKPT({value})", succeeds=False)
    caller.call("CALL", program, params, "BRKPT(*ENTRY)", succeeds=False)
    if member == "FREE":
        def change():
            source(editor, member, "RPGLE", text + "// Edited during a stop\n", replace=True)

        try:
            frames, status, result = inspect_call(caller, program, params, "*ENTRY", [5], before_reply=change)
            check("concurrent source change cancels a paused invocation",
                  status == "failed" and result["code"] == "CPF0001" and "TOTAL=" not in result["message"])
            caller.call("CALL", program, params, "DSPMODE(*CHANNEL)", "BRKPT(*ENTRY)", succeeds=False)
        finally:
            source(editor, member, "RPGLE", text, replace=True)


def development(endpoint, check):
    with closing(Session(endpoint)) as session:
        session.socket.settimeout(150)
        session.call("CRTSRCPF", "FILE(QGPL/DEVSRC)")
        session.call("CRTOUTQ", "OUTQ(QGPL/DEVLIST)")

        def compile(command, name, *options, succeeds=True):
            return session.call(command, f"PGM(QGPL/{name})", "SRCFILE(QGPL/DEVSRC)", f"SRCMBR({name})",
                                "OUTPUT(*PRINT)", "OUTQ(QGPL/DEVLIST)", *options, succeeds=succeeds)

        source(session, "BADFIX", "C", "int main(void) { return missing; }\n")
        error = compile("CRTPGM", "BADFIX", succeeds=False)
        check("diagnostics point at the invalid C member", "missing" in error["message"])
        session.call("CALL", "PGM(QGPL/BADFIX)", succeeds=False)
        source(session, "BADFIX", "C", '#include <stdio.h>\nint main(void) { puts("EDITED-C"); return 0; }\n',
               replace=True)
        compile("CRTPGM", "BADFIX")
        check("corrected member runs after revision check",
              "EDITED-C" in session.call("CALL", "PGM(QGPL/BADFIX)")["message"])
        source(session, "COBCHILD", "CBL", """identification division.
program-id. cob-child.
procedure division.
 display "COB-INSTALLED"
 stop run.
""")
        compile("CRTCBLPGM", "COBCHILD")
        source(session, "DEVCL", "CLP", "PGM\nCALL PGM(QGPL/BADFIX)\nCALL PGM(QGPL/COBCHILD)\nENDPGM\n")
        compile("CRTCLPGM", "DEVCL")
        output = session.call("CALL", "PGM(QGPL/DEVCL)")["message"]
        check("installed CL calls corrected C and COBOL in sequence",
              "EDITED-C" in output and "COB-INSTALLED" in output)
        for member, fmt, params, args, expected in [
            ("FREE", "FREE", "PRICE QTY", "12.50 3", "37.50"),
            ("COLUMN", "COLUMN", "PHASE", "0", "0.40"),
        ]:
            text = Path("/opt/l400/rpg/probes", member.lower() + ".rpgle").read_text()
            source(session, member, "RPGLE", text)
            compile("CRTRPGPGM", member, f"SRCFMT(*{fmt})", f"PARMVAR({params})", "RESULTVAR(TOTAL)")
            description = records(session, "DSPPGM", f"PGM(QGPL/{member})", "DETAIL(*BINDING)")[0]
            check("catalog retains the " + fmt + " RPG source and compiler",
                  description["TOOLCHAIN"] == "rpg400c" and description["ATTRIBUTE"] == "RPGLE"
                  and description["INPUT_COUNT"] == "1")
            output = session.call("CALL", f"PGM(QGPL/{member})", f"PARM({args})")["message"]
            check("installed RPG " + fmt + " computes exact decimal result", expected in output)
            session.call("CALL", f"PGM(QGPL/{member})", "PARM(bad extra argument)", succeeds=False)
            with closing(Session(endpoint)) as caller:
                caller.call("STRCMTCTL")
                initial = caller.call("STRSQL", "SELECT pg_backend_pid()", structured=True)["tables"]
                inspect_native(caller, session, member, args, text, expected, check)
                retained = caller.call("CALL", f"PGM(QGPL/{member})", f"PARM({args})")
                check("retained PostgreSQL job calls RPG " + fmt + " without a second connection",
                      expected in retained["message"] and
                      initial == caller.call("STRSQL", "SELECT pg_backend_pid()", structured=True)["tables"])
                caller.call("ROLLBACK")
        listings = records(session, "WRKSPLF", "OUTQ(QGPL/DEVLIST)")
        check("six private compiler listings, including the failed build, held for review",
              len(listings) == 6 and all(r["NAME"] == "L4COMPILE" and r["STATE"] == "Held" for r in listings))
    binding_and_sql(endpoint, check)


def service_bindings(terminal, check):
    """The lab supplies a trusted construction package. The job never loads its bytes."""
    abi = dict(operating_system="linux", architecture="x86_64", endian="little",
               pointer_bits=64, environment="musl")
    export = dict(name="PING", native_symbol="dev_ping_v1", semantic_version=1,
                  parameters=[], result=None, context="none")
    descriptor = dict(descriptor_version=1, abi="l400-service-text-static-v1", provider="DEVSRV",
                      producer="c400c-service1", target=abi, exports=[export])
    pkg = Path("/l400/QGPL/DEVPKG")
    if (os.environ.get("L400_DISPOSABLE") != "installed-orders"
            and "rdinit=/probe/init" not in Path("/proc/cmdline").read_text().split()):
        raise RuntimeError("Expected disposable catalog")
    if pkg.exists() or pkg.is_symlink():
        raise RuntimeError("Expected a new service package in the disposable installation")
    with tempfile.TemporaryDirectory(prefix="dev-service-") as work:
        config, source = Path(work) / "service.json", Path(work) / "provider.c"
        config.write_text(json.dumps(descriptor, separators=(",", ":")))
        source.write_text('#include "l400_service_v1.h"\n'
                          'uint32_t dev_ping_v1(void *state, const l400_service_call_v1 *call) {\n'
                          '  (void)state; return call ? L400_SERVICE_OK : L400_SERVICE_ARGUMENT;\n}\n')
        built = subprocess.run(["/opt/l400/bin/c400c", "--srvpgm", "--service-descriptor", config,
                                "--input", source, "--output", pkg], stdout=subprocess.PIPE,
                               timeout=90, text=True, check=True)
        contract = hashlib.sha256(config.read_bytes()).hexdigest()
        artifact = hashlib.sha256(pkg.read_bytes()).hexdigest()
        check("installed c400c built a private, non-executable package for the declared service ABI",
              "CONTRACT_SHA256=" + contract in built.stdout and pkg.stat().st_mode & 0o777 == 0o600)
    with closing(terminal()) as job, closing(terminal("operone")) as peer:
        service, directory = "SRVPGM(QGPL/DEVSRV)", "BNDDIR(QGPL/DEVLINK)"
        spec = (service, "FROMFILE(QGPL/DEVPKG)")
        job.call("CRTSRVPGM", *spec)
        job.call("CRTSRVPGM", *spec, succeeds=False)
        item, = records(job, "DSPSRVPGM", service)
        check("published service preserves the contract, symbol and exact package",
              bool(item["OBJID"]) and item["LANGUAGE"] == "c" and item["EXPORT"] == "PING"
              and item["SYMBOL"] == export["native_symbol"] and item["VERSION"] == "1"
              and item["CONTRACT_SHA256"] == contract
              and item["ARTIFACT_SHA256"] == artifact)
        job.call("L400BNDSRV", service, f"CONTRACT({contract})")
        bad = "CONTRACT(" + "0" * 64 + ")"
        job.call("L400BNDSRV", service, bad, succeeds=False)
        job.call("CRTBNDDIR", directory, "ENTRY(QGPL/DEVSRV QGPL/DEVSRV)", succeeds=False)
        job.call("CRTBNDDIR", directory, "ENTRY(QGPL/DEVSRV)")
        row, = records(job, "DSPBNDDIR", directory)
        pin = row["DIRECTORY_SHA256"]
        job.call("L400BNDSRV", directory, bad, succeeds=False)
        checked, = records(job, "L400BNDSRV", directory, f"CONTRACT({pin})")
        check("a bad contract or duplicate entry leaves the pinned live directory unchanged",
              checked == row and pin != contract
              and all(row[k] == item[k] for k in ("SRVPGM", "OBJID", "ARTIFACT_SHA256", "CONTRACT_SHA256"))
              and records(job, "DSPSRVPGM", service) == [item])
        bind = (directory, f"CONTRACT({pin})")
        peer.call("DSPSRVPGM", service, succeeds=False)
        peer.call("DSPBNDDIR", directory, succeeds=False)
        job.call("GRTOBJAUT", "OBJ(QGPL/DEVLINK)", "OBJTYPE(*FILE)", "USER(OPERONE)", "AUT(*USE)")
        peer.call("L400BNDSRV", *bind, succeeds=False)
        grant = ("OBJ(QGPL/DEVSRV)", "OBJTYPE(*SRVPGM)", "USER(OPERONE)")
        job.call("GRTOBJAUT", *grant, "AUT(*USE)")
        authorized, = records(peer, "L400BNDSRV", *bind)
        job.call("RVKOBJAUT", *grant, "AUT(*ALL)")
        peer.call("L400BNDSRV", *bind, succeeds=False)
        check("live service permission is required in addition to access to the directory",
              authorized == row and records(job, "L400BNDSRV", *bind) == [row])


def binding_and_sql(endpoint, check):
    """Use the same job before and after its first physical PostgreSQL query."""
    with closing(Session(endpoint)) as dev, closing(Session(endpoint)) as observer:
        dev.socket.settimeout(150)
        dev.call("CRTSRCPF", "FILE(QGPL/DEVSQL)")
        dev.call("CRTPF", "FILE(QGPL/EDTOTAL)", "FIELDS(AMOUNT:DEC:18:2)", "KEY(AMOUNT)", "UNIQUE(*YES)")
        backend = rows(dev, "SELECT pg_backend_pid()")
        for name, function in (("OTHER", "wrong"), ("CORRECT", "answer")):
            source(dev, name, "C", f"int {function}(void) {{return 42;}}\n", file="DEVSQL")
            dev.call("CRTCMOD", f"MODULE(QGPL/{name})", "SRCFILE(QGPL/DEVSQL)", f"SRCMBR({name})")
        source(dev, "BOUND", "C", '#include <stdio.h>\nextern int answer(void);\n'
               'int main(void) {printf("BOUND=%d\\n",answer());return 0;}\n', file="DEVSQL")
        target = ("PGM(QGPL/BOUND)", "SRCFILE(QGPL/DEVSQL)", "SRCMBR(BOUND)")
        failure = dev.call("CRTPGM", *target, "MODULE(QGPL/OTHER)", succeeds=False)
        dev.call("CALL", "PGM(QGPL/BOUND)", succeeds=False)
        dev.call("CRTPGM", *target, "MODULE(QGPL/CORRECT)")
        check("a real unresolved module fails before publication and the corrected binding executes",
              "answer" in failure["message"] and "BOUND=42" in dev.call("CALL", "PGM(QGPL/BOUND)")["message"])
        source(dev, "ADDAMT", "CBL", """identification division.
program-id. COBAMOUNT.
data division.
working-storage section.
exec sql begin declare section end-exec.
01 AMOUNT pic s9(16)v9(2) comp-3.
01 SQLSTATE pic x(5).
exec sql end declare section end-exec.
procedure division.
    move 9007199254740992.03 to AMOUNT
    add 0.10 to AMOUNT end-add
    move '00000' to SQLSTATE
    exec sql insert into qgpl.edtotal(amount) values(:AMOUNT) end-exec
    if CPROD-STATUS not = 0 goback returning 7 end-if
    if SQLSTATE not = '00000' goback returning 8 end-if
    goback returning 0.
end program COBAMOUNT.
""", file="DEVSQL")
        inputs = ("SRCFILE(QGPL/DEVSQL)", "SRCMBR(ADDAMT)", "SRCFMT(*FREE)", "SQLPREFIX(CPROD)")
        dev.call("CRTCBLMOD", "MODULE(QGPL/ADDMOD)", *inputs)
        dev.call("CRTCBLPGM", "PGM(QGPL/ADDAMT)", *inputs)
        query = "SELECT amount FROM qgpl.edtotal"
        amount = [["9007199254740992.13"]]
        for action in ("ROLLBACK", "COMMIT"):
            dev.call("STRCMTCTL")
            dev.call("CALL", "PGM(QGPL/ADDAMT)")
            dev.call("WRKMBRPDM", "FILE(QGPL/DEVSQL)")
            dev.call("WRKJOBQ", "JOBQ(QBATCH)")
            dev.call("ADDPFM", "FILE(QGPL/DEVSQL)", "MBR(REJECT)", succeeds=False)
            dev.call("CRTCBLPGM", "PGM(QGPL/REJECT)", *inputs, succeeds=False)
            check("COBSQL2 runs in the original transaction before " + action,
                  rows(dev, query) == amount and rows(observer, query) == []
                  and rows(dev, "SELECT pg_backend_pid()") == backend)
            dev.call(action)
            check("exact COBOL decimal is visible only after COMMIT (" + action + ")",
                  rows(observer, query) == (amount if action == "COMMIT" else []))
        dev.call("STRCMTCTL")
        dev.call("CALL", "PGM(QGPL/ADDAMT)", succeeds=False)
        dev.call("ROLLBACK")
        check("duplicate COBOL key leaves the committed row and physical session intact",
              rows(dev, query) == amount and rows(dev, "SELECT pg_backend_pid()") == backend
              and all(row["MEMBER"] != "REJECT" for row in records(dev, "WRKMBRPDM", "FILE(QGPL/DEVSQL)")))
