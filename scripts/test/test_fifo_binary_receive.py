#!/usr/bin/env python3
"""Bounded FIFO binary receipt with native C/COBOL/CL, offline synthetic fixtures."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import socket
import struct
import subprocess
import tempfile
import threading
import time

from binary_data_queue_probe import COBOL_SOURCE
from fifo_binary_probe import C_SOURCE, COBOL_EMPTY_SOURCE, cl_source
from test_runtime_database import Session


def receive_frame(stream):
    def exact(size):
        result = b""
        while len(result) < size:
            data = stream.recv(size - len(result))
            if not data:
                raise EOFError("Fixture channel closed")
            result += data
        return result
    length = struct.unpack("!I", exact(4))[0]
    if length > 1024 * 1024:
        raise ValueError("Fixture frame exceeds runtime limit")
    return exact(length)


def send_frame(stream, payload):
    stream.sendall(struct.pack("!I", len(payload)) + payload)


@contextmanager
def response_fixture(path, actual, mode):
    """Same-UID Unix proxy, authentic backend SESSION; mutate/drop only its reply."""
    listener = socket.socket(socket.AF_UNIX)
    listener.bind(str(path))
    listener.listen(2)
    listener.settimeout(10)
    evidence = {"mode": mode, "accepts": 0, "receives_forwarded": 0}

    def serve():
        try:
            client, _ = listener.accept()
            evidence["accepts"] += 1
            with client, socket.socket(socket.AF_UNIX) as backend:
                client.settimeout(10)
                backend.settimeout(10)
                backend.connect(str(actual))
                while True:
                    try:
                        request = receive_frame(client)
                    except EOFError:
                        break
                    decoded = json.loads(request)
                    send_frame(backend, request)
                    reply = receive_frame(backend)
                    if decoded["command"].upper() == "RCVDTAQ":
                        evidence["receives_forwarded"] += 1
                        observed = json.loads(reply)
                        if observed["code"] != "CPF0000":
                            raise AssertionError(observed)
                        evidence["committed_receipt_length"] = observed["tables"][0]["rows"][0][3]
                        if mode == "drop":
                            break
                        table = observed["tables"][0]
                        if mode == "bad-hex":
                            table["rows"][0][4] = "gg"
                        elif mode == "bad-length":
                            table["rows"][0][3] = "99999999999999"
                        elif mode == "wrong-cap":
                            table["rows"][0][5] = "1000"
                        elif mode == "missing-field":
                            table["rows"][0][4] = None
                        else:
                            raise ValueError(mode)
                        reply = json.dumps(observed).encode()
                    send_frame(client, reply)
            # A second destructive command must not create a fresh connection.
            listener.settimeout(0.25)
            try:
                extra, _ = listener.accept()
                evidence["accepts"] += 1
                extra.close()
            except TimeoutError:
                pass
        except Exception as error:
            evidence["error"] = repr(error)

    thread = threading.Thread(target=serve, daemon=True)
    thread.start()
    try:
        yield evidence
    finally:
        thread.join(timeout=12)
        listener.close()
        if thread.is_alive() or "error" in evidence:
            raise AssertionError(evidence)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--cobol-toolchain-root", type=Path)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence; use a new path")
    binaries = args.bin_dir.resolve()
    include = Path(__file__).resolve().parents[2] / "libl400/include"
    result = {"result": "failed", "scope": "Synthetic sled FIFO binary receipt; native same-UID C/COBOL/CL, no ISO/full or application exactly-once claim",
              "uid": os.getuid(), "checks": [], "commands": [], "response_fixtures": []}
    environment = dict(os.environ, L400_LIB_PATH=str(binaries), L400_TOOLCHAIN_ARTIFACT_ONLY="1")
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        environment.pop(key, None)
    if args.cobol_toolchain_root:
        cob = args.cobol_toolchain_root.resolve()
        environment.update({"COBC": str(cob / "usr/bin/cobc"), "COB_CONFIG_DIR": str(cob / "usr/share/gnucobol/config"),
                            "COB_COPY_DIR": str(cob / "usr/share/gnucobol/copy"), "COB_CFLAGS": f"-std=gnu17 -I{cob / 'usr/include'}",
                            "COB_LIBS": f"-L{cob / 'usr/lib/x86_64-linux-gnu'} -lcob",
                            "LD_LIBRARY_PATH": str(cob / "usr/lib/x86_64-linux-gnu") + os.pathsep + environment.get("LD_LIBRARY_PATH", "")})
    child = session = None

    def check(label, valid):
        if not valid:
            raise AssertionError(label)
        result["checks"].append(label)
        print("PASS", label, flush=True)

    def run(argv, env=environment):
        process = subprocess.run([str(a) for a in argv], env=env, capture_output=True, text=True, timeout=45)
        result["commands"].append({"argv": [str(a) for a in argv], "exit": process.returncode, "stdout": process.stdout[-16384:], "stderr": process.stderr[-16384:]})
        if process.returncode:
            raise RuntimeError(f"Command failed: {argv[0]} exit {process.returncode}: {process.stdout[-2000:]} {process.stderr[-2000:]}")
        return process

    def row(response):
        table = response["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    try:
        with tempfile.TemporaryDirectory(prefix="linux400-fifo-binary-") as temporary:
            directory = Path(temporary)
            root, endpoint = directory / "root", directory / "runtime.sock"
            service_log = directory / "service.log"
            run([binaries / "l400-bootstrap", "--root", root, "--quiet"])
            root.chmod(0o700)

            def start():
                nonlocal child, session
                with service_log.open("a") as log:
                    child = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(endpoint)], env=environment, stdout=log, stderr=log)
                deadline = time.monotonic() + 10
                while True:
                    if child.poll() is not None or time.monotonic() > deadline:
                        raise RuntimeError(service_log.read_text())
                    try:
                        session = Session(endpoint)
                        break
                    except (FileNotFoundError, ConnectionRefusedError):
                        time.sleep(0.01)
                check("runtime authenticates the current real UID", session.info["uid"] == os.getuid())

            def stop():
                nonlocal child, session
                if session:
                    session.close()
                    session = None
                if child:
                    child.terminate()
                    child.wait(timeout=10)
                    child = None

            try:
                start()
                session.call("CRTDTAQ", "DTAQ(QGPL/FIFOABI)")
                identity = row(session.call("DSPDTAQ", "DTAQ(QGPL/FIFOABI)", structured=True))["ID"]
                native_env = dict(environment, L400_RUNTIME_SOCKET=str(endpoint))

                def send(hexadecimal):
                    session.call("SNDDTAQ", "DTAQ(QGPL/FIFOABI)", f"DATAHEX('{hexadecimal}')")

                def count():
                    return row(session.call("DSPDTAQ", "DTAQ(QGPL/FIFOABI)", structured=True))["COUNT"]

                def receive(maximum=64512, succeeds=True, structured=True):
                    return session.call("RCVDTAQ", "DTAQ(QGPL/FIFOABI)", "RCVFMT(*HEX)", f"MAXLEN({maximum})", succeeds=succeeds, structured=structured)

                c_source, c_binary = directory / "fifo.c", directory / "fifo-c"
                c_source.write_text(C_SOURCE)
                run(["cc", c_source, "-I", include, binaries / "libl400.a", "-lm", "-ldl", "-lpthread", "-o", c_binary])
                # Reuse the former ABI probe, changing only queue and receipt column.
                cobol = COBOL_SOURCE.replace("DTAQ(QGPL/BINABI) KEYHEX(01) PEEK(*NO)", "DTAQ(QGPL/FIFOABI) RCVFMT(*HEX)").replace("by value size 4 7", "by value size 4 4").replace("@ID@", identity)
                cobol_binary = directory / "fifo-cobol"
                cobol_source = directory / "fifo.cbl"
                cobol_source.write_text(cobol)
                run([binaries / "cob400c", "--input", cobol_source, "--output", cobol_binary, "--include", include])
                empty_source, empty_binary = directory / "empty.cbl", directory / "empty-cobol"
                empty_source.write_text(COBOL_EMPTY_SOURCE)
                run([binaries / "cob400c", "--input", empty_source, "--output", empty_binary, "--include", include])
                all_bytes = bytes(range(256)).hex()
                for name, binary, argv, payload in [
                    ("C empty", c_binary, ["empty"], ""),
                    ("COBOL empty", empty_binary, [], ""),
                    ("C raw/cached", c_binary, ["bytes"], all_bytes),
                    ("C head limit retry", c_binary, ["limit"], all_bytes),
                    ("COBOL raw/cached", cobol_binary, [], all_bytes),
                ]:
                    send(payload)
                    run([binary, *argv], native_env)
                    check(name + " receipt preserves exact bytes and consumes one entry despite cached retries", count() == "0")

                def compile_cl(name, source):
                    path, binary = directory / (name + ".clp"), directory / name
                    path.write_text(source)
                    run([binaries / "clc", "--input", path, "--output", binary])
                    return binary

                for label, capacity, payload, maximum in [("cl-bytes", 512, all_bytes, None), ("cl-empty", 1, "", None), ("cl-odd", 5, "00ff", None), ("cl-exact", 2000, "ff" * 1000, 1000), ("cl-zero", 8, "", 0)]:
                    binary = compile_cl(label, cl_source(capacity, payload, maximum=maximum))
                    send(payload)
                    run([binary], native_env)
                    check(label + " exact length and blank-padded hex", count() == "0")
                limited = compile_cl("cl-small", cl_source(5, expected_error="CPF0001"))
                send("00ff80")
                run([limited], native_env)
                check("CL inferred cap rejects oversized head, clears outputs/-1 and MONMSG handles CPF", count() == "1" and row(receive())["DATA_HEX"] == "00ff80")
                empty = compile_cl("cl-empty-queue", cl_source(8, expected_error="CPF0001"))
                run([empty], native_env)
                check("CL empty queue is error with sentinel -1 distinct from successful empty length0", count() == "0")
                unavailable = compile_cl("cl-no-runtime", cl_source(8, expected_error="CPF9898"))
                send("ff")
                run([unavailable], dict(environment, L400_ROOT=str(root)))
                check("CL without configured runtime fails without local queue fallback", count() == "1" and row(receive())["DATA_HEX"] == "ff")

                for spec in ["RCVFMT(*TEXT)", "MAXLEN(1)", "RCVFMT(*HEX) MAXLEN(-1)", "RCVFMT(*HEX) MAXLEN(64513)", "RCVFMT(*HEX) WAIT(31)", "RCVFMT(*HEX) PEEK(*NO)", "RCVFMT(*HEX) KEYHEX(01)", "RCVFMT(*HEX) KEYORDER(EQ)", "RCVFMT(*HEX) OBJID(wrong)"]:
                    send("00ff")
                    failed = session.call("RCVDTAQ", "DTAQ(QGPL/FIFOABI)", spec, succeeds=False, structured=True)
                    check("invalid receive contract has no effect: " + spec, failed["code"] == "CPF0006" and not failed.get("tables") and count() == "1" and row(receive())["DATA_HEX"] == "00ff")

                maximum = "00" * 64512
                send(maximum)
                before = session.call("DSPDTAQ", "DTAQ(QGPL/FIFOABI)", structured=True)
                stop()
                start()
                after = session.call("DSPDTAQ", "DTAQ(QGPL/FIFOABI)", structured=True)
                check("actual runtime restart preserves complete FIFO bytes, ID and sequence", before["tables"] == after["tables"])
                check("max64512 head is preserved at64511 and accepted completely at64512", receive(64511, succeeds=False)["code"] == "CPF0001" and row(receive())["DATA_HEX"] == maximum)
                session.call("SNDDTAQ", "DTAQ(QGPL/FIFOABI)", "MSG('✓ legacy')")
                check("legacy text receive retains UTF8 message", session.call("RCVDTAQ", "DTAQ(QGPL/FIFOABI)")["message"] == "✓ legacy")
                send("00ff80")
                check("explicit hex remains lossless when structured flag is false", receive(structured=False)["message"] == "00ff80")

                # Native transport failure after the real server committed removal.
                send(all_bytes)
                send("aa")
                with response_fixture(directory / "drop.sock", endpoint, "drop") as observed:
                    run([c_binary, "disconnect"], dict(native_env, L400_RUNTIME_SOCKET=str(directory / "drop.sock")))
                result["response_fixtures"].append(observed)
                check("lost ACK causes terminal native session, no reconnect/replay or second consumption", observed["accepts"] == 1 and observed["receives_forwarded"] == 1 and count() == "1" and row(receive())["DATA_HEX"] == "aa")
                malformed = compile_cl("cl-malformed", cl_source(8, expected_error="CPF0006"))
                for mode in ["bad-hex", "bad-length", "wrong-cap", "missing-field"]:
                    send("ff")
                    send("aa")
                    path = directory / (mode + ".sock")
                    with response_fixture(path, endpoint, mode) as observed:
                        run([malformed], dict(native_env, L400_RUNTIME_SOCKET=str(path)))
                    result["response_fixtures"].append(observed)
                    check("CL rejects malformed receipt atomically without another receive: " + mode, observed["receives_forwarded"] == 1 and count() == "1" and row(receive())["DATA_HEX"] == "aa")

                def producer(number):
                    peer = Session(endpoint)
                    try:
                        for index in range(20):
                            peer.call("SNDDTAQ", "DTAQ(QGPL/FIFOABI)", f"DATAHEX({bytes([number, index]).hex()})")
                    finally:
                        peer.close()

                with ThreadPoolExecutor(max_workers=4) as pool:
                    list(pool.map(producer, range(4)))
                view = session.call("DSPDTAQ", "DTAQ(QGPL/FIFOABI)", structured=True)["tables"][1]
                expected = [dict(zip(view["columns"], row)) for row in view["rows"]]

                def consumer(_):
                    peer = Session(endpoint)
                    consumed = []
                    try:
                        for _ in range(20):
                            consumed.append(row(peer.call("RCVDTAQ", "DTAQ(QGPL/FIFOABI)", "RCVFMT(*HEX)", "MAXLEN(2)", structured=True)))
                    finally:
                        peer.close()
                    return consumed

                with ThreadPoolExecutor(max_workers=4) as pool:
                    actual = [receipt for group in pool.map(consumer, range(4)) for receipt in group]
                ordered = sorted(actual, key=lambda r: int(r["SEQUENCE"]))
                check("concurrent authenticated producers/consumers preserve unique sequences and exact contents", len(actual) == 80 and [(r["SEQUENCE"], r["DATA_HEX"]) for r in ordered] == [(r["SEQUENCE"], r["DATA_HEX"]) for r in expected] and count() == "0")
                check("per-producer FIFO order is stable across concurrent sessions", all([bytes.fromhex(r["DATA_HEX"])[1] for r in ordered if bytes.fromhex(r["DATA_HEX"])[0] == n] == list(range(20)) for n in range(4)))
                result["sources_sha256"] = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in directory.iterdir() if p.suffix in [".c", ".cbl", ".clp"]}
                result["result"] = "passed"
            finally:
                stop()
                result["service_log"] = service_log.read_text()[-16384:]
    except Exception as error:
        result["error"] = repr(error)
        raise
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    main()
