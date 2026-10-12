#!/usr/bin/env python3
"""Offline OpenSSH -> real TUI in a disposable container, no host SSH changes."""
import argparse
import errno
import fcntl
import hashlib
import json
import os
from pathlib import Path
import pty
import re
import select
import shutil
import struct
import subprocess
import tempfile
import termios
import time
import uuid

IMAGE = "ubuntu@sha256:3595d7fc4286a33fad0fd853a4063e654287a9c3787437d7937c94ca3f7a804e"


def run(*args, check=True):
    result = subprocess.run(args, capture_output=True, text=True, timeout=30)
    if check and result.returncode:
        raise RuntimeError(f"{args[:3]}: {result.stdout}{result.stderr}")
    return result


def dependencies(paths):
    """Read ELF dependency paths; copy bytes, never chmod build/system artifacts."""
    found = set(paths)
    for path in paths:
        output = run("ldd", str(path)).stdout
        for line in output.splitlines():
            match = re.search(r"(?:=>\s+)?(/[^\s]+)\s+\(", line)
            if match:
                found.add(Path(match.group(1)))
            if "not found" in line:
                raise RuntimeError(f"Unavailable dependency: {line}")
    # Keep the image's matched libc/loader: this cached image is newer than
    # the build host. Replacing them downgrades its own system utilities.
    glibc = {"libc.so.6", "libm.so.6", "libresolv.so.2", "libpthread.so.0", "librt.so.1", "libdl.so.2", "libutil.so.1", "ld-linux-x86-64.so.2"}
    return sorted(path for path in found if path.name not in glibc)


class TerminalClient:
    def __init__(self, command, width=80):
        self.master, self.slave = pty.openpty()
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", 27 if width == 132 else 24, width, 0, 0))
        self.original_flags = termios.tcgetattr(self.slave)[3]
        self.process = subprocess.Popen(command, stdin=self.slave, stdout=self.slave, stderr=self.slave)
        self.output = b""

    def read(self, seconds=0.1):
        if select.select([self.master], [], [], seconds)[0]:
            try:
                self.output += os.read(self.master, 65536)
            except OSError as error:
                if error.errno != errno.EIO:
                    raise
        return re.sub(r"\x1b\[[0-?]*[ -/]*[@-~]", "", self.output.decode(errors="replace"))

    def expect(self, text, seconds=15):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if text in self.read():
                return
            if self.process.poll() is not None:
                break
        raise AssertionError(f"Terminal missing {text!r}: {self.output[-3000:]!r}")

    def send(self, value):
        os.write(self.master, value)

    def finish(self):
        end = time.monotonic() + 10
        while self.process.poll() is None and time.monotonic() < end:
            self.read()
        if self.process.poll() is None:
            raise AssertionError("SSH session stayed alive after terminal ended")
        for _ in range(3):
            self.read(0)
        flags = termios.tcgetattr(self.slave)[3]
        mask = termios.ICANON | termios.ECHO
        if flags & mask != self.original_flags & mask:
            raise AssertionError("Client terminal was not restored")
        return self.process.returncode

    def close(self):
        if self.process.poll() is None:
            self.process.kill()
        self.process.wait(timeout=5)
        os.close(self.master)
        os.close(self.slave)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tui", type=Path, default=Path("target/debug/os400-tui"))
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    name = "linux400-ssh-tui-" + uuid.uuid4().hex
    evidence = {"scope": "offline disposable OpenSSH/real TUI; no host SSH/production/ISO certification", "checks": [], "sessions": [], "result": "failed"}
    created = False
    server = None
    clients = []

    def verify(label, condition):
        if not condition:
            raise AssertionError(label)
        evidence["checks"].append(label)
        print("PASS", label, flush=True)

    def inside(*command, check=True):
        return run("docker", "exec", name, *command, check=check)

    def processes(binary):
        # Inspect only disposable-container processes; never kill by global name.
        script = 'for p in /proc/[0-9]*; do [ "$(readlink "$p/exe" 2>/dev/null)" = "$1" ] && printf "%s\\n" "${p##*/}"; done; exit 0'
        uid = "1001:1001" if binary == "/usr/local/bin/os400-tui" else "0:0"
        return run("docker", "exec", "--user", uid, name, "sh", "-c", script, "probe", binary).stdout.splitlines()

    def no_tui():
        end = time.monotonic() + 5
        while time.monotonic() < end:
            if not processes("/usr/local/bin/os400-tui"):
                return True
            time.sleep(0.1)
        return False

    try:
        with tempfile.TemporaryDirectory(prefix="linux400-ssh-e2e-") as directory:
            root = Path(directory)
            executables = [Path("/usr/sbin/sshd"), Path("/usr/lib/openssh/sshd-session"), Path("/usr/lib/openssh/sshd-auth"), Path("/usr/bin/ssh"), args.tui.resolve(strict=True)]
            create = ["docker", "create", "--name", name, "--network", "none", "--label", "linux400.purpose=ssh-tui-e2e"]
            hashes = {}
            for index, source in enumerate(dependencies(executables)):
                copy = root / f"artifact-{index}"
                shutil.copyfile(source, copy)
                copy.chmod(0o555)
                destination = "/usr/local/bin/os400-tui" if source == executables[-1] else str(source)
                create += ["--mount", f"type=bind,source={copy},target={destination},readonly"]
                hashes[destination] = hashlib.sha256(copy.read_bytes()).hexdigest()
            evidence["artifact_hashes"] = hashes
            for kind in ["host", "client"]:
                run("ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", str(root / f"{kind}.key"))
            host_public = (root / "host.key.pub").read_text().split()
            (root / "known_hosts").write_text("[127.0.0.1]:22222 " + " ".join(host_public[:2]) + "\n")
            (root / "sshd_config").write_text("Port 22222\nListenAddress 127.0.0.1\nHostKey /fixture/host.key\nPidFile /fixture/sshd.pid\nAuthorizedKeysFile /home/compileuser/.ssh/authorized_keys\nAllowUsers compileuser\nPubkeyAuthentication yes\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nUsePAM no\nPermitRootLogin no\nAllowTcpForwarding no\nX11Forwarding no\nPermitTunnel no\nLogLevel VERBOSE\n")
            entry = root / "session"
            entry.write_text((Path(__file__).resolve().parents[1] / "runtime/l400-session.sh").read_text())
            entry.chmod(0o555)
            create += ["--mount", f"type=bind,source={entry},target=/usr/local/bin/l400-session,readonly", IMAGE, "sleep", "600"]
            run(*create)
            created = True
            run("docker", "start", name)
            inside("sh", "-c", "mkdir -p /fixture /run/sshd; groupadd -g 1001 compileuser; useradd -m -u 1001 -g 1001 -s /usr/local/bin/l400-session compileuser; passwd -d compileuser; useradd -r -M -s /usr/sbin/nologin sshd; mkdir -p /home/compileuser/.ssh; chmod 700 /home/compileuser/.ssh; chown 1001:1001 /home/compileuser/.ssh")
            for file in ["sshd_config", "known_hosts", "host.key", "client.key"]:
                run("docker", "cp", str(root / file), f"{name}:/fixture/{file}")
            run("docker", "cp", str(root / "client.key.pub"), f"{name}:/home/compileuser/.ssh/authorized_keys")
            inside("sh", "-c", "chmod 600 /fixture/host.key /fixture/client.key /home/compileuser/.ssh/authorized_keys; chown 1001:1001 /home/compileuser/.ssh/authorized_keys")
            inside("/usr/sbin/sshd", "-t", "-f", "/fixture/sshd_config")
            server = subprocess.Popen(["docker", "exec", name, "/usr/sbin/sshd", "-D", "-e", "-f", "/fixture/sshd_config"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            ssh = ["/usr/bin/ssh", "-F", "/dev/null", "-p", "22222", "-i", "/fixture/client.key", "-o", "IdentitiesOnly=yes", "-o", "StrictHostKeyChecking=yes", "-o", "UserKnownHostsFile=/fixture/known_hosts", "-o", "GlobalKnownHostsFile=/dev/null", "-o", "BatchMode=yes", "-o", "ConnectTimeout=3"]
            ready = False
            for _ in range(30):
                probe = inside(*ssh, "-T", "compileuser@127.0.0.1", check=False)
                if "terminal interactiva" in probe.stderr:
                    ready = True
                    break
                if server.poll() is not None:
                    raise RuntimeError("Fixture sshd stopped: " + server.communicate()[1])
                time.sleep(0.1)
            verify("OpenSSH authenticates synthetic key and rejects non-PTY entry", ready and probe.returncode == 1)
            mode = json.loads(run("docker", "inspect", name).stdout)[0]
            verify("Fixture has no external network or published host ports", mode["HostConfig"]["NetworkMode"] == "none" and not mode["HostConfig"]["PortBindings"])
            for width, scenario in [(80, "exit"), (132, "disconnect"), (80, "failure")]:
                terminal = TerminalClient(["docker", "exec", "-it", name, *ssh, "-tt", "compileuser@127.0.0.1"], width)
                clients.append(terminal)
                terminal.expect("Sign On")
                pids = processes("/usr/local/bin/os400-tui")
                verify(f"{scenario}: real TUI starts exactly once", len(pids) == 1)
                status = inside("cat", f"/proc/{pids[0]}/status").stdout
                verify(f"{scenario}: TUI retains authenticated UID1001", "Uid:\t1001\t1001\t1001\t1001" in status)
                size = run("docker", "exec", "--user", "1001:1001", name, "stty", "-F", f"/proc/{pids[0]}/fd/0", "size").stdout.strip()
                verify(f"{scenario}: SSH PTY preserves screen geometry", size == f"{27 if width == 132 else 24} {width}")
                terminal.send(b"\r")
                terminal.expect("Enter a user profile.")
                verify(f"{scenario}: terminal input produces coherent product validation", True)
                if scenario == "exit":
                    terminal.send(b"\x1bOR")
                elif scenario == "disconnect":
                    ssh_pids = processes("/usr/bin/ssh")
                    verify("Disconnect targets only one fixture SSH client", len(ssh_pids) == 1)
                    inside("kill", "-KILL", ssh_pids[0])
                else:
                    inside("kill", "-TERM", pids[0])
                code = terminal.finish()
                verify(f"{scenario}: connection ends and client terminal is restored", code == 0 if scenario == "exit" else code != 0)
                verify(f"{scenario}: no residual TUI or shell fallback", no_tui())
                evidence["sessions"].append({"scenario": scenario, "width": width, "code": code, "transcript": terminal.output.decode(errors="replace")})
                terminal.close()
                clients.remove(terminal)
            remote = inside(*ssh, "-T", "compileuser@127.0.0.1", "touch /fixture/shell-escaped", check=False)
            verify("Remote exec is denied with product message", remote.returncode == 1 and "terminal del producto" in remote.stderr)
            verify("Remote command never executes", inside("test", "-e", "/fixture/shell-escaped", check=False).returncode == 1)
            evidence["result"] = "passed"
    except BaseException as error:
        evidence["error"] = str(error)
        raise
    finally:
        for terminal in clients:
            terminal.close()
        if created:
            evidence["container_logs"] = run("docker", "logs", name, check=False).stderr
            evidence["container_state"] = json.loads(run("docker", "inspect", name).stdout)[0]["State"]
            run("docker", "rm", "-f", name, check=False)
        if server is not None:
            stdout, stderr = server.communicate(timeout=10)
            evidence["server"] = {"returncode": server.returncode, "stdout": stdout, "stderr": stderr}
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")


if __name__ == "__main__":
    main()
