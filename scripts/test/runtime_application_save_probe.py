"""Recover a complete disposable application through authenticated save commands."""
from contextlib import closing
from hashlib import sha256
import json
import os
import platform
import subprocess
from pathlib import Path
import tempfile

from order_report_probe import records, rows

LIB = "LIB(APPSAVE)"
SRC = "FILE(APPSAVE/SOURCE)"
SAVE = "SAVF(APPTEST)"
CONFIRM = "CONFIRM(*YES)"
FILE = "FILE(APPSAVE/RUN)"
PGM = "PGM(APPSAVE/RUN)"
HEADER = b"L400-LIBRARY-2\n"


def source(job, name, kind, text):
    member = f"MBR({name})"
    job.call("ADDPFM", SRC, member, f"SRCTYPE({kind})", f"TEXT('{name} example')")
    doc, = records(job, "L400SRC", "OP(READ)", SRC, member)
    literal = text.replace("'", "''")
    job.call("L400SRC", "OP(WRITE)", SRC, member, f"CONTENT('{literal}')", f"REVISION({doc['REVISION']})")


def build_service(root, compiler):
    """Build an ordinary catalog package. No dynamic loading is permitted."""
    target = dict(operating_system="linux", architecture=platform.machine(),
                  endian="little", pointer_bits=64,
                  environment="gnu" if platform.libc_ver()[0] == "glibc" else "musl")
    export = dict(name="PING", native_symbol="app_ping_v1", semantic_version=1,
                  parameters=[], result=None, context="none")
    descriptor = dict(descriptor_version=1, abi="l400-service-text-static-v1", provider="APPSERVICE",
                      producer="c400c-service1", target=target, exports=[export])
    with tempfile.TemporaryDirectory(prefix="app-service-", dir=root.parent) as temp:
        path = Path(temp)
        config = path / "descriptor.json"
        config.write_text(json.dumps(descriptor, separators=(",", ":")))
        src = path / "provider.c"
        src.write_text('#include "l400_service_v1.h"\n'
                       'uint32_t app_ping_v1(void *state, const l400_service_call_v1 *call) {\n'
                       ' (void)state; return call ? L400_SERVICE_OK : L400_SERVICE_ARGUMENT;\n}\n')
        include = Path(__file__).resolve().parents[2] / "libl400/include"
        env = dict(os.environ, L400_ROOT=str(root))
        subprocess.run([compiler, "--srvpgm", "--service-descriptor", config, "--input", src,
                        "--output", root / "APPSAVE/PACKAGE", "-I", include],
                       env=env, check=True, timeout=60, stdout=subprocess.PIPE)


def exercise(connect, root, compiler, check):
    """root must be the new private test root, never an installed system."""
    if root == Path("/l400") or root.is_symlink() or (root / "APPSAVE").exists():
        raise ValueError("A fresh disposable root is required")
    with closing(connect()) as creator:
        creator.call("CRTLIB", LIB)
    build_service(root, compiler)
    with closing(connect()) as job:
        service = "SRVPGM(APPSAVE/APPSERVICE)"
        directory = "BNDDIR(APPSAVE/LINKS)"
        job.call("CRTSRVPGM", service, "FROMFILE(APPSAVE/PACKAGE)")
        job.call("CRTBNDDIR", directory, "ENTRY(APPSAVE/APPSERVICE)")
        binding, = records(job, "DSPBNDDIR", directory)
        job.call("CRTSRCPF", SRC)
        program = "PGM\nSNDPGMMSG MSG('RESTORED-APP')\nENDPGM\n"
        source(job, "HELLO", "CLP", program)
        job.call("CRTCLPGM", PGM, "SRCFILE(APPSAVE/SOURCE)", "SRCMBR(HELLO)", "L400CTX(*JOB)")
        source(job, "MATH", "C", "int double_amount(int v) {return v*2;}\n")
        job.call("CRTCMOD", "MODULE(APPSAVE/MATH)", "SRCFILE(APPSAVE/SOURCE)", "SRCMBR(MATH)")
        source(job, "CALC", "C", '#include <stdio.h>\nint double_amount(int);\nint main(int argc, char **argv) {printf("ANSWER=%d\\n",double_amount(21)); if(argc==3) printf("[%s][%s]\\n",argv[1],argv[2]); return 0;}\n')
        job.call("CRTPGM", "PGM(APPSAVE/CALC)", "SRCFILE(APPSAVE/SOURCE)", "SRCMBR(CALC)", "MODULE(APPSAVE/MATH)")
        command = "APPSAVE/DOUBLE"
        selector = f"CMD({command})"
        target = "PGM(APPSAVE/CALC)"
        for args in [
            (selector,), (selector, PGM), (selector, "PGM(QGPL/CALC)"),
            ("CMD(QSYS/CALL)", target), ("CMD(QTEMP/TEST)", target),
            (selector, target, "SHELL(*YES)"), (selector, target, target),
        ]:
            job.call("CRTCMD", *args, succeeds=False)
        job.call("CRTCMD", selector, target, "TEXT('Double the order')")
        job.call("CRTCMD", selector, target, succeeds=False)
        defined, = records(job, "DSPCMD", selector)
        check("qualified application command and prefix inventory expose only the authorized program",
              defined["CMD"] == "DOUBLE" and target in defined["TEXT"]
              and records(job, "WRKCMD", "CMD(APPSAVE/D*)") == [defined]
              and not records(job, "WRKCMD", "CMD(APPSAVE/*ALL)", "AUTH(*CHANGE)"))
        check("application binding preserves quoted character parameters",
              "[two words][O'Brien]" in job.call(command, "PARM('two words' 'O''Brien')")["message"])
        for args in [(PGM,), ("PARM(A)", "PARM(B)"), ("PARM(A) LIB(QGPL)",), ("DSPMODE(*CHANNEL)",)]:
            job.call(command, *args, succeeds=False)
        examples = Path(__file__).resolve().parents[2] / "examples/order_entry_memory"
        for name, compiler_command in [("DISPLAY", "CRTDSPF"), ("REPORT", "CRTPRTF")]:
            source(job, name, "DDS", (examples / (name.lower() + ".dds")).read_text())
            job.call(compiler_command, f"FILE(APPSAVE/{name})", "SRCFILE(APPSAVE/SOURCE)", f"SRCMBR({name})")
        options = json.dumps([dict(number=1, label="Run report", command="CALL PGM(APPSAVE/RUN)")])
        job.call("CRTMNU", "MENU(APPSAVE/TOOLS)", "TEXT('Application')", f"OPTIONS('{options}')")
        job.call("CRTPF", FILE, "FIELDS(K:INT)", "KEY(K)")
        job.call("CRTLF", "FILE(APPSAVE/BYKEY)", "SRCFILE(APPSAVE/RUN)", "KEY(K)")
        job.write("APPSAVE/RUN", {"K": "37"})
        job.call("CRTDTAARA", "DTAARA(APPSAVE/FLAG)", "TYPE(*CHAR)", "LEN(4)", "VALUE(TEST)")
        job.call("CRTDTAQ", "DTAQ(APPSAVE/WAIT)")
        job.call("SNDDTAQ", "DTAQ(APPSAVE/WAIT)", "MSG(TEST)")
        job.call("GRTOBJAUT", "OBJ(APPSAVE/RUN)", "OBJTYPE(*PGM)", "USER(*PUBLIC)", "AUT(*USE)")
        before = {(r["NAME"], r["TYPE"]): r["ID"] for r in records(job, "WRKOBJ", "OBJ(APPSAVE/*ALL)")}
        saved, = records(job, "SAVLIB", LIB, SAVE)
        pin = "SHA256(" + saved["SHA256"] + ")"
        blob = (root / ".save-files/APPTEST.savf").read_bytes()
        check("application receipt pins all components including same-name program and PF",
              len(before) == 15 and blob.startswith(HEADER) and saved["SHA256"] == sha256(blob).hexdigest())
        listing, = records(job, "WRKSAVF", SAVE)
        check("private inventory reports an unchecked size without supplying the digest",
              set(listing) == {"SAVF", "MODIFIED_UTC", "BYTES", "STATUS"}
              and listing["SAVF"] == "APPTEST" and listing["STATUS"] == "UNCHECKED"
              and listing["BYTES"] == str(len(blob)) and len(listing["MODIFIED_UTC"]) == 19)
        job.call("WRKSAVF", SAVE, "AFTER(X)", succeeds=False)
        job.call("WRKSAVF", "SAVF(../APPTEST)", succeeds=False)
        job.call("DSPSAVF", SAVE, succeeds=False)
        check("inspection verifies all constructors without running application code",
              records(job, "DSPSAVF", SAVE, pin) == [saved] and "ANSWER=" not in json.dumps(saved))
        job.call("RSTLIB", LIB, SAVE, pin, CONFIRM, succeeds=False)
        for name in ["BYKEY", "RUN"]:
            job.call("DLTOBJ", f"OBJ(APPSAVE/{name})", "OBJTYPE(*FILE)", CONFIRM)
        for name, kind in [("DOUBLE", "*CMD"), ("WAIT", "*DTAQ"), ("FLAG", "*DTAARA"), ("RUN", "*PGM"), ("CALC", "*PGM"), ("MATH", "*MODULE"), ("TOOLS", "*MENU")]:
            job.call("DLTOBJ", f"OBJ(APPSAVE/{name})", f"OBJTYPE({kind})", CONFIRM)
        # A verified save must be usable without moving files behind the catalog.
        location = "OBJ(APPSAVE/SOURCE)"
        kind = "OBJTYPE(*FILE)"
        pin_source = f"OBJID({before['SOURCE', '*FILE']})"
        members = records(job, "WRKMBRPDM", SRC)
        job.call("DLTOBJ", location, kind, pin_source, CONFIRM, succeeds=False)
        check("deleting a populated source file preserves every member",
              len(members) == 5 and records(job, "WRKMBRPDM", SRC) == members)
        for member in members:
            job.call("DLTMBR", SRC, f"MBR({member['MEMBER']})", f"REVISION({member['REVISION']})", CONFIRM)
        for arguments in [(kind,), (pin_source,), (kind, "OBJID(stale)")]:
            job.call("DLTOBJ", location, *arguments, CONFIRM, succeeds=False)
        job.call("DLTOBJ", location, kind, pin_source, succeeds=False)
        check("an empty source file still requires its type, ID and confirmation",
              records(job, "DSPOBJD", location, kind)[0]["ID"] == before["SOURCE", "*FILE"])
        for name in ["DISPLAY", "REPORT", "SOURCE", "LINKS", "APPSERVICE", "PACKAGE"]:
            (kind, identity), = [(t, i) for (n, t), i in before.items() if n == name]
            job.call("DLTOBJ", f"OBJ(APPSAVE/{name})", f"OBJTYPE({kind})", f"OBJID({identity})", CONFIRM)
        lib = root / "APPSAVE"
        check("application restore starts with the original empty library", list(lib.iterdir()), [])
        for index, content in enumerate(damaged(blob)):
            name = f"CORRUPT{index}"
            path = root / ".save-files" / (name + ".savf")
            with path.open("xb") as stream:
                path.chmod(0o600)
                stream.write(content)
            digest = "SHA256(" + sha256(content).hexdigest() + ")"
            job.call("DSPSAVF", f"SAVF({name})", digest, succeeds=False)
            job.call("RSTLIB", LIB, f"SAVF({name})", digest, CONFIRM, succeeds=False)
            check(f"invalid application component {index} leaves both stores empty",
                  not list(lib.iterdir()) and not records(job, "WRKOBJ", "OBJ(APPSAVE/*ALL)"))
        restored, = records(job, "RSTLIB", LIB, SAVE, pin, CONFIRM)
        check("verified application receipt survives restore", restored, saved)
    with closing(connect()) as job:
        after = {(r["NAME"], r["TYPE"]): r["ID"] for r in records(job, "WRKOBJ", "OBJ(APPSAVE/*ALL)")}
        check("all filesystem IDs survive and data files receive distinct new IDs",
              before.keys() == after.keys() and all((after[k] != v) == (k in {("RUN","*FILE"),("BYKEY","*FILE")})
                                                    for k,v in before.items()))
        for name, kind in sorted(after):
            if kind != "*DTAQ":
                job.call("CHKOBJINT", f"OBJ(APPSAVE/{name})", f"OBJTYPE({kind})")
        checked = records(job, "L400BNDSRV", directory, f"CONTRACT({binding['DIRECTORY_SHA256']})")
        check("binding directory resolves the same local service, bytes, contract and export",
              checked == [binding] and records(job, "DSPSRVPGM", service)[0]["EXPORT"] == "PING")
        doc, = records(job, "L400SRC", "OP(READ)", SRC, "MBR(HELLO)")
        check("source text, language and description survive", [doc["CONTENT"],doc["SRCTYPE"],doc["TEXT"]],
              [program,"CLP","HELLO example"])
        check("menu retains its program target", records(job, "GO", "MENU(APPSAVE/TOOLS)")[0]["COMMAND"],"CALL PGM(APPSAVE/RUN)")
        check("restored CL program executes separately from same-name data",
              "RESTORED-APP" in job.call("CALL", PGM)["message"] and rows(job, "SELECT k FROM appsave.run") == [["37"]])
        check("restored application command resolves its original program",
              defined == records(job, "DSPCMD", selector)[0] and "ANSWER=42" in job.call(command)["message"])
        check("restored native program retains its module binding",
              "ANSWER=42" in job.call("CALL", "PGM(APPSAVE/CALC)")["message"])
        job.call("CRTPGM", "PGM(APPSAVE/REBUILD)", "SRCFILE(APPSAVE/SOURCE)", "SRCMBR(CALC)", "MODULE(APPSAVE/MATH)")
        check("restored module and source build an independent working program",
              "ANSWER=42" in job.call("CALL", "PGM(APPSAVE/REBUILD)")["message"])
        check("area and queue contents survive one library publication",
              job.call("RTVDTAARA", "DTAARA(APPSAVE/FLAG)")["message"] == "TEST"
              and "TEST" in job.call("RCVDTAQ", "DTAQ(APPSAVE/WAIT)")["message"])

        job.call("DLTOBJ", "OBJ(APPSAVE/CALC)", "OBJTYPE(*PGM)", CONFIRM)
        job.call("CRTPGM", target, "SRCFILE(APPSAVE/SOURCE)", "SRCMBR(CALC)", "MODULE(APPSAVE/MATH)")
        job.call(command, succeeds=False)
        job.call("DSPCMD", selector, succeeds=False)
        job.call("CHKOBJINT", "OBJ(APPSAVE/DOUBLE)", "OBJTYPE(*CMD)", succeeds=False)
        job.call("SAVLIB", LIB, "SAVF(STALECMD)", succeeds=False)
        check("recompiling the target under the old name cannot repoint an existing command",
              not records(job, "WRKCMD", "CMD(APPSAVE/*ALL)") and "ANSWER=42" in job.call("CALL", target)["message"])
        job.call("DLTOBJ", "OBJ(APPSAVE/DOUBLE)", "OBJTYPE(*CMD)", CONFIRM)
        job.call("CRTCMD", selector, target)
        check("explicit recreation binds the replacement",
              "ANSWER=42" in job.call(command)["message"] and records(job, "DSPCMD", selector)[0]["ID"] != defined["ID"])


def damaged(blob):
    """Re-pin each invalid envelope to test checks inside the outer digest."""
    yield blob[:-1]
    yield blob.replace(HEADER, b"L400-LIBRARY-1\n", 1)
    offset = len(HEADER)
    while offset < len(blob):
        tag = blob[offset]
        length = int.from_bytes(blob[offset + 1:offset + 5], "big")
        part = blob[offset + 5:offset + 5 + length]
        if tag == 4:
            split = 4 + int.from_bytes(part[:4], "big")
            header = json.loads(part[4:split])
            payload = part[split:]
            name = header["catalog"][1]["path"]
            if name in {"APPSAVE/CALC", "APPSAVE/SOURCE", "APPSAVE/LINKS", "APPSAVE/TOOLS", "APPSAVE/DOUBLE"}:
                if name.endswith("LINKS"):
                    binding = json.loads(payload)
                    binding["entries"][0]["object_id"] = "0" * 32
                    payload = json.dumps(binding, separators=(",", ":")).encode()
                    header["catalog"][1]["content"] = sha256(payload).hexdigest()
                elif name.endswith("DOUBLE"):
                    binding = json.loads(payload)
                    binding["object_id"] = "0" * 32
                    payload = json.dumps(binding, separators=(",", ":")).encode()
                    header["catalog"][1]["content"] = sha256(payload).hexdigest()
                elif name.endswith("TOOLS"):
                    header["catalog"][1]["attributes"]["user.l400.untracked"] = [65]
                elif name.endswith("CALC"):
                    payload = payload[:-1] + bytes([payload[-1] ^ 1])
                    header["catalog"][1]["content"] = sha256(payload).hexdigest()
                else:
                    header["members"][0]["name"] = "../ESCAPE"
                raw = json.dumps(header, ensure_ascii=False, separators=(",", ":")).encode()
                altered = len(raw).to_bytes(4, "big") + raw + payload
                yield blob[:offset + 1] + len(altered).to_bytes(4, "big") + altered + blob[offset + 5 + length:]
        offset += 5 + length
