#!/usr/bin/env python3
"""Exact DEC data areas with real native C/COBOL/CL and private runtime fixtures."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import time

from decimal_data_area_probe import C_SOURCE, COBOL_SOURCE, cl_source
from test_runtime_database import Session


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--cobol-toolchain-root", type=Path)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve previous evidence; use a new path")
    binaries = args.bin_dir.resolve()
    include = Path(__file__).resolve().parents[2] / "libl400/include"
    evidence = {"result": "failed", "scope": "Synthetic exact decimal areas, same-UID native C/COBOL/CL; no general typed ABI, SQL transaction or ISO/full claim", "uid": os.getuid(), "checks": [], "commands": []}
    environment = dict(os.environ, L400_LIB_PATH=str(binaries), L400_TOOLCHAIN_ARTIFACT_ONLY="1")
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        environment.pop(key, None)
    if args.cobol_toolchain_root:
        cob = args.cobol_toolchain_root.resolve()
        environment.update({"COBC": str(cob / "usr/bin/cobc"), "COB_CONFIG_DIR": str(cob / "usr/share/gnucobol/config"), "COB_COPY_DIR": str(cob / "usr/share/gnucobol/copy"), "COB_CFLAGS": f"-std=gnu17 -I{cob / 'usr/include'}", "COB_LIBS": f"-L{cob / 'usr/lib/x86_64-linux-gnu'} -lcob", "LD_LIBRARY_PATH": str(cob / "usr/lib/x86_64-linux-gnu") + os.pathsep + environment.get("LD_LIBRARY_PATH", "")})
    child = session = None

    def check(label, valid):
        if not valid:
            raise AssertionError(label)
        evidence["checks"].append(label)
        print("PASS", label, flush=True)

    def run(argv, env=environment):
        result = subprocess.run([str(a) for a in argv], env=env, capture_output=True, text=True, timeout=40)
        evidence["commands"].append({"argv": [str(a) for a in argv], "exit": result.returncode, "stdout": result.stdout[-8192:], "stderr": result.stderr[-8192:]})
        if result.returncode:
            raise RuntimeError(f"{argv[0]} exit {result.returncode}: {result.stdout[-2000:]} {result.stderr[-2000:]}")
        return result

    def row(response):
        table = response["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    try:
        with tempfile.TemporaryDirectory(prefix="linux400-decimal-area-") as temporary:
            directory = Path(temporary)
            root, endpoint, log_path = directory / "root", directory / "runtime.sock", directory / "runtime.log"
            run([binaries / "l400-bootstrap", "--root", root, "--quiet"])
            root.chmod(0o700)
            toolchain_config = directory / "toolchain.json"
            toolchain_config.write_text(json.dumps({"library_directory": str(binaries), "cl": str(binaries / "clc")}))
            toolchain_config.chmod(0o600)

            def start():
                nonlocal child, session
                with log_path.open("a") as log:
                    child = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(endpoint), "--toolchain-config", str(toolchain_config)], env=environment, stdout=log, stderr=log)
                deadline = time.monotonic() + 10
                while True:
                    if child.poll() is not None or time.monotonic() > deadline:
                        raise RuntimeError(log_path.read_text())
                    try:
                        session = Session(endpoint)
                        break
                    except (FileNotFoundError, ConnectionRefusedError):
                        time.sleep(0.01)
                check("runtime authenticates actual current UID", session.info["uid"] == os.getuid())

            def stop():
                nonlocal child, session
                if session:
                    session.close()
                    session = None
                if child:
                    child.terminate()
                    child.wait(timeout=10)
                    child = None

            def read(name="DECAMT"):
                return row(session.call("RTVDTAARA", f"DTAARA(QGPL/{name})", structured=True))

            def create(name, precision, scale, value=None):
                parameters = [f"DTAARA(QGPL/{name})", "TYPE(*DEC)", f"LEN({precision} {scale})"]
                if value is not None:
                    parameters.append(f"VALUE('{value}')")
                session.call("CRTDTAARA", *parameters)

            try:
                start()
                create("DECAMT", 18, 2, "-9007199254740992.03")
                initial = read()
                check("exact signed decimal metadata uses precision rather than encoded byte length", initial == {"TYPE": "*DEC", "LENGTH": "18", "POS": "1", "LEN": "18", "VALUE": "-9007199254740992.03", "PRECISION": "18", "SCALE": "2"})
                c_source, c_binary = directory / "decimal.c", directory / "decimal-c"
                c_source.write_text(C_SOURCE)
                run(["cc", c_source, "-I", include, binaries / "libl400.a", "-lm", "-ldl", "-lpthread", "-o", c_binary])
                native = dict(environment, L400_RUNTIME_SOCKET=str(endpoint))
                check("native C preserves exact signed bytes metadata CPF and cache on buffer resize", "DECIMAL_C_EXACT" in run([c_binary], native).stdout and read() == initial)
                create("DECCOB", 18, 2, "9007199254740992.03")
                cobol_source, cobol_binary = directory / "decimal.cbl", directory / "decimal-cobol"
                cobol_source.write_text(COBOL_SOURCE)
                run([binaries / "cob400c", "--input", cobol_source, "--output", cobol_binary, "--include", include])
                check("native COBOL reads computes packed decimal and writes exact amount above2^53", "DECIMAL_COBOL_PACKED_EXACT" in run([cobol_binary], native).stdout and read("DECCOB")["VALUE"] == "9007199254740992.04")

                def compile_cl(name, source):
                    path, binary = directory / (name + ".clp"), directory / name
                    path.write_text(source)
                    run([binaries / "clc", "--input", path, "--output", binary])
                    return binary

                for name, capacity, expected, error, configured in [("exact", 24, initial["VALUE"], None, True), ("small", 19, None, "CPF0006", True), ("unconfigured", 24, None, "CPF9898", False)]:
                    binary = compile_cl(name, cl_source(capacity, expected, error))
                    run([binary], native if configured else dict(environment, L400_ROOT=str(root)))
                    check("CL " + name + " projection preserves exact value or clears stale output with MONMSG", read() == initial)
                source = cl_source(24, initial["VALUE"], area="QTEMP/LOCALDEC").replace("RTVDTAARA", "CRTDTAARA DTAARA(QTEMP/LOCALDEC) TYPE(*DEC) LEN(18 2) VALUE(0)\nCHGDTAARA DTAARA(QTEMP/LOCALDEC) VALUE(-9007199254740992.03)\nRTVDTAARA", 1)
                run([compile_cl("cl-create-change", source)], native)
                check("CL list-valued precision scale creation and whole-value change use shared grammar", True)
                for name, precision, scale, value in [("DECMAX", 63, 0, "-" + "9" * 63), ("DECFRAC", 63, 63, "-0." + "9" * 63), ("DECZERO", 1, 1, "-0.0"), ("DECDEFAULT", 4, 2, None)]:
                    create(name, precision, scale, value)
                    expected = {"DECZERO": "0.0", "DECDEFAULT": "0.00"}.get(name, value)
                    check("native service exact precision scale boundary: " + name, read(name)["VALUE"] == expected)
                maximum = "-0." + "9" * 63
                run([compile_cl("cl-max", cl_source(66, maximum, area="QGPL/DECFRAC"))], native)
                check("CL retrieves the maximum66-byte canonical decimal without truncating", True)

                # Typed subset: exact DEC descriptor match, whole value, no
                # implicit casting, padding, rounding or truncation.
                def typed_source(area, precision, scale, expected):
                    return f"PGM\nDCL VAR(&V) TYPE(*DEC) LEN({precision} {scale}) VALUE(0)\nRTVDTAARA DTAARA({area}) CLVAR(&V)\nIF COND(&V *NE {expected}) THEN(SNDPGMMSG MSG('BAD_TYPED_VALUE') MSGTYPE(*ESCAPE))\nENDPGM\n"
                for area, precision, scale, expected in [("DECAMT",18,2,initial["VALUE"]),("DECMAX",63,0,"-"+"9"*63),("DECFRAC",63,63,maximum),("DECZERO",1,1,"0.0"),("DECDEFAULT",4,2,"0.00")]:
                    run([compile_cl("typed-"+area,typed_source("QGPL/"+area,precision,scale,expected))],native)
                    check("typed DEC receipt preserves exact value and descriptor: "+area,read(area)["VALUE"]==expected)
                session.call("CRTDTAARA","DTAARA(QGPL/TYPEDFLAG)","TYPE(*LGL)","LEN(1)")
                session.call("CRTDTAARA","DTAARA(QGPL/EMPTYFLAG)","TYPE(*LGL)","LEN(1)")
                session.call("CRTDTAARA","DTAARA(QGPL/TEXTDEC)","TYPE(*CHAR)","LEN(4)","VALUE(1.00)")
                for name, area, precision, scale, cpf in [("precision","QGPL/DECAMT",20,2,"CPF0006"),("scale","QGPL/DECAMT",18,3,"CPF0006"),("character","QGPL/TEXTDEC",4,2,"CPF0006"),("logical","QGPL/TYPEDFLAG",1,0,"CPF0006"),("missing","QGPL/ABSENTDEC",18,2,"CPF0001")]:
                    for flag in ["TYPEDFLAG","EMPTYFLAG"]:session.call("CHGDTAARA",f"DTAARA(QGPL/{flag})","VALUE(0)")
                    source = f"PGM\nDCL VAR(&V) TYPE(*DEC) LEN({precision} {scale}) VALUE(123)\nRTVDTAARA DTAARA({area}) CLVAR(&V)\nMONMSG MSGID({cpf}) EXEC(CHGDTAARA DTAARA(QGPL/TYPEDFLAG) VALUE(1))\nIF COND(&V *EQ 0) THEN(SNDPGMMSG MSG('STALE_DECIMAL') MSGTYPE(*ESCAPE))\nMONMSG MSGID(CPF0006) EXEC(CHGDTAARA DTAARA(QGPL/EMPTYFLAG) VALUE(1))\nENDPGM\n"
                    run([compile_cl("typed-bad-"+name,source)],native)
                    check("typed "+name+" error preserves CPF and clears numeric output before monitor",session.call("RTVDTAARA","DTAARA(QGPL/TYPEDFLAG)")["message"]=="1" and session.call("RTVDTAARA","DTAARA(QGPL/EMPTYFLAG)")["message"]=="1")
                unconfigured="PGM\nDCL VAR(&V) TYPE(*DEC) LEN(18 2) VALUE(123)\nRTVDTAARA DTAARA(QGPL/DECAMT) CLVAR(&V)\nMONMSG MSGID(CPF9898) EXEC(SNDPGMMSG MSG('NO_LOCAL_FALLBACK'))\nENDPGM\n"
                check("typed retrieval without configured runtime has no local fallback", "NO_LOCAL_FALLBACK" in run([compile_cl("typed-no-runtime",unconfigured)],dict(environment,L400_ROOT=str(root))).stdout)
                good=typed_source("QGPL/DECAMT",18,2,initial["VALUE"]).replace("ENDPGM","CHGDTAARA DTAARA(QGPL/TYPEDFLAG) VALUE(1)\nENDPGM")
                session.call("CRTSRCPF","FILE(QGPL/DECLSRC)")
                def cataloged(member, program, text):
                    session.call("ADDPFM","FILE(QGPL/DECLSRC)",f"MBR({member})","SRCTYPE(CLP)")
                    revision=session.call("L400SRC","OP(READ)","FILE(QGPL/DECLSRC)",f"MBR({member})",structured=True)["tables"][0]["rows"][0][1]
                    quoted="'"+text.replace("'","''")+"'"
                    session.call("L400SRC","OP(WRITE)","FILE(QGPL/DECLSRC)",f"MBR({member})",f"CONTENT({quoted})",f"REVISION({revision})")
                    session.call("CRTCLPGM",f"PGM(QGPL/{program})","SRCFILE(QGPL/DECLSRC)",f"SRCMBR({member})")
                cataloged("TYPED","TYPEDRTV",good)
                session.call("CHGDTAARA","DTAARA(QGPL/TYPEDFLAG)","VALUE(0)")
                called=session.call("CALL","PGM(QGPL/TYPEDRTV)")
                check("cataloged typed CL compiles from SRC and CALL keeps caller job and exact branch",called["session"]["job_id"]==session.info["job_id"] and session.call("RTVDTAARA","DTAARA(QGPL/TYPEDFLAG)")["message"]=="1")
                bad=good.replace("LEN(18 2)","LEN(20 2)")
                cataloged("BAD","TYPEDBAD",bad)
                session.call("CHGDTAARA","DTAARA(QGPL/TYPEDFLAG)","VALUE(0)")
                failed=session.call("CALL","PGM(QGPL/TYPEDBAD)",succeeds=False)
                check("unhandled typed CPF0006 propagates from CALL and prevents later write",failed["code"]=="CPF0006" and session.call("RTVDTAARA","DTAARA(QGPL/TYPEDFLAG)")["message"]=="0")
                for index, change in enumerate([("LEN(18 2)","LEN(18)"),("LEN(18 2)","LEN(0 0)"),("LEN(18 2)","LEN(64 0)"),("LEN(18 2)","LEN(2 3)"),("CLVAR(&V)","POS(1) CLVAR(&V)"),("CLVAR(&V)","LEN(18) CLVAR(&V)"),("PGM\n","PGM PARM(&V)\n")]):
                    path=directory/f"typed-invalid-{index}.clp";binary=directory/f"typed-invalid-{index}"
                    path.write_text(typed_source("QGPL/DECAMT",18,2,initial["VALUE"]).replace(*change))
                    rejected=subprocess.run([str(binaries/"clc"),"--input",str(path),"--output",str(binary)],env=environment,capture_output=True,text=True,timeout=40)
                    check("invalid typed destination rejected before artifact: "+str(change),rejected.returncode!=0 and not binary.exists())
                evidence["typed_receipt_contract"]={"descriptor":"exact precision/scale identity","precision_domain":[1,63],"whole_area_only":True,"general_typed_abi":False}

                attribute = "user.l400.data_area"
                area_path = root / "QGPL/DECAMT"
                before = os.getxattr(area_path, attribute)
                identity = os.getxattr(area_path, "user.l400.id")
                check("decimal object remains private mode0600", area_path.stat().st_mode & 0o777 == 0o600)
                for field in ["VALUE(1.001)", "VALUE(10000000000000000)", "VALUE('')", "VALUE(1e0)", "VALUE(NaN)", "VALUE(' 1')", "VALUE(0) POS(1)", "VALUE(0) LEN(18)"]:
                    session.call("CHGDTAARA", "DTAARA(QGPL/DECAMT)", field, succeeds=False)
                    check("rejected decimal change has no effect: " + field, os.getxattr(area_path, attribute) == before and read() == initial)
                for field in ["LEN(1)", "LEN(0 0)", "LEN(64 0)", "LEN(2 3)", "LEN(4 2) VALUE(100)"]:
                    session.call("CRTDTAARA", "DTAARA(QGPL/DECBAD)", "TYPE(*DEC)", field, succeeds=False)
                    check("invalid decimal create leaves no object: " + field, not (root / "QGPL/DECBAD").exists())
                corrupt = b"L4A3D\x12\x02\0\x05-0.00"
                os.setxattr(area_path, attribute, corrupt)
                session.call("RTVDTAARA", "DTAARA(QGPL/DECAMT)", succeeds=False)
                session.call("CHGDTAARA", "DTAARA(QGPL/DECAMT)", "VALUE(0)", succeeds=False)
                check("noncanonical persisted data cannot be normalized or repaired through normal commands", os.getxattr(area_path, attribute) == corrupt)
                os.setxattr(area_path, attribute, before)  # Restore only this synthetic corruption fixture.
                stop()
                start()
                check("actual runtime restart preserves exact decimal identity payload precision and scale", read() == initial and os.getxattr(area_path, attribute) == before and os.getxattr(area_path, "user.l400.id") == identity)

                session.call("CHGDTAARA","DTAARA(QGPL/TYPEDFLAG)","VALUE(0)")
                session.call("CALL","PGM(QGPL/TYPEDRTV)")
                check("cataloged typed decimal receipt remains correct after runtime restart",session.call("RTVDTAARA","DTAARA(QGPL/TYPEDFLAG)")["message"]=="1")

                def writer(number):
                    peer = Session(endpoint)
                    accepted, refused = [], 0
                    try:
                        for index in range(10):
                            value = f"{number}{index:02}.01"
                            payload = json.dumps({"version": 1, "command": "CHGDTAARA", "arguments": ["DTAARA(QGPL/DECAMT)", f"VALUE({value})"], "structured": False}).encode()
                            peer.socket.sendall(struct.pack("!I", len(payload)) + payload)
                            response = json.loads(peer.receive(struct.unpack("!I", peer.receive(4))[0]))
                            if response["code"] == "CPF0000":
                                accepted.append(value.lstrip("0") or "0")
                            elif response["code"] == "CPF3202":
                                refused += 1
                            else:
                                raise AssertionError(response)
                    finally:
                        peer.close()
                    return accepted, refused

                with ThreadPoolExecutor(max_workers=4) as pool:
                    outcomes = list(pool.map(writer, range(1, 5)))
                accepted = [value for values, _ in outcomes for value in values]
                evidence["concurrent_changes"] = {"accepted": len(accepted), "refused_busy_without_retry": sum(n for _, n in outcomes)}
                check("concurrent changes return complete canonical values without torn payload or implicit retries", accepted and read()["VALUE"] in accepted and os.getxattr(area_path, "user.l400.id") == identity)
                evidence["sources_sha256"] = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in directory.iterdir() if p.suffix in [".c", ".cbl", ".clp"]}
                evidence["result"] = "passed"
            finally:
                stop()
                evidence["runtime_log"] = log_path.read_text()[-8192:]
    except Exception as error:
        evidence["error"] = repr(error)
        raise
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")


if __name__ == "__main__":
    main()
