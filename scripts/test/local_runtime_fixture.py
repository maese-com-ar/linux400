"""Private same-UID local runtime only. No containers, accounts or host setup."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
from test_runtime_database import Session


class PrivateRuntime:
    def __init__(self, binaries, batch_execution_seconds=None, *, require_command_catalog=False):
        self.binaries = Path(binaries).resolve()
        self.batch_execution_seconds = batch_execution_seconds
        self.require_command_catalog = require_command_catalog
        self.env = dict(os.environ)
        for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
            self.env.pop(key, None)
        self.child = self.session = None
        self.calls = []
        self.runtime_log = ""
        self.source_created = False

    def __enter__(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="l400-private-local-")
        self.directory = Path(self.temporary.name)
        self.root = self.directory / "root"
        self.endpoint = self.directory / "runtime.sock"
        self.log = self.directory / "runtime.log"
        self.config = self.directory / "toolchain.json"
        try:
            subprocess.run([str(self.binaries / "l400-bootstrap"), "--root", str(self.root), "--quiet"], env=self.env, check=True, capture_output=True)
            self.root.chmod(0o700)
            self.config.write_text(json.dumps({"library_directory": str(self.binaries), "c": str(self.binaries / "c400c"), "cl": str(self.binaries / "clc")}))
            self.config.chmod(0o600)
            self.start()
            return self
        except BaseException:
            self.__exit__(None, None, None)
            raise

    def start(self):
        if self.child is not None:
            raise RuntimeError("Private runtime already started")
        with self.log.open("a") as stream:
            arguments = [str(self.binaries / "l400-runtime"), "--root", str(self.root), "--socket", str(self.endpoint), "--toolchain-config", str(self.config)]
            if self.require_command_catalog:
                arguments.append("--require-command-catalog")
            if self.batch_execution_seconds is not None:
                arguments.extend(["--batch-execution-seconds", str(self.batch_execution_seconds)])
            self.child = subprocess.Popen(arguments, env=self.env, stdout=stream, stderr=stream)
        deadline = time.monotonic() + 10
        while self.session is None:
            if self.child.poll() is not None or time.monotonic() > deadline:
                raise RuntimeError(self.log.read_text(errors="replace"))
            try:
                self.session = Session(self.endpoint)
            except (FileNotFoundError, ConnectionRefusedError):
                time.sleep(.01)

    def stop(self):
        if self.session:
            self.session.close()
            self.session = None
        if self.child:
            self.child.terminate()
            try:
                self.child.wait(timeout=10)
            except subprocess.TimeoutExpired:
                self.child.kill()
                self.child.wait(timeout=5)
            self.child = None
        if self.log.exists():
            self.runtime_log = self.log.read_text(errors="replace")

    def __exit__(self, *_):
        try:
            self.stop()
        finally:
            self.temporary.cleanup()

    def call(self, command, *arguments, success=True):
        response = self.session.call(command, *arguments, succeeds=success, structured=True)
        self.calls.append({"command": command, "arguments": arguments, "response": response})
        return response

    def metadata(self, command):
        response = self.call("DSPCMD", f"CMD({command})")
        table = response["tables"][1]
        return [dict(zip(table["columns"], row)) for row in table["rows"]]

    def prompted(self, command, **values):
        arguments = []
        for parameter in self.metadata(command):
            name = parameter["PARAMETER"]
            value = str(values.pop(name, parameter["DEFAULT"]))
            if not value:
                if parameter["REQUIRED"] == "true":
                    raise ValueError("Required prompted choice: " + name)
                continue
            arguments.append(f"{name}({value})")
        if values:
            raise ValueError("Unknown prompted choices: " + repr(values))
        return arguments

    def compile_member(self, name, source, kind="CLP"):
        if not self.source_created:
            self.call("CRTSRCPF", "FILE(QGPL/CTXSRC)")
            self.source_created = True
        self.call("ADDPFM", "FILE(QGPL/CTXSRC)", f"MBR({name})", f"SRCTYPE({kind})")
        revision = self.call("L400SRC", "OP(READ)", "FILE(QGPL/CTXSRC)", f"MBR({name})")["tables"][0]["rows"][0][1]
        quoted = "'" + source.replace("'", "''") + "'"
        self.call("L400SRC", "OP(WRITE)", "FILE(QGPL/CTXSRC)", f"MBR({name})", f"CONTENT({quoted})", f"REVISION({revision})")
        self.call("CRTPGM" if kind == "C" else "CRTCLPGM", f"PGM(QGPL/{name})", "SRCFILE(QGPL/CTXSRC)", f"SRCMBR({name})")

    def state(self):
        return json.loads((self.root / ".scheduler/state.json").read_text())
