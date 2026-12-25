# SPDX-License-Identifier: MIT OR Apache-2.0
"""Transfer one independently pinned Linux/400 PTF locally or via mutual TLS."""
import argparse
import ctypes
import ipaddress
import json
import os
from pathlib import Path
import socket
import ssl
import stat
import struct
import subprocess
import sys
import tarfile
import tempfile
import time

import l400_ptf_payload as payload
import l400_ptf_signature as signature
from l400_system_image import require

PROTOCOL = "l400-ptf/1"
REQUEST = struct.Struct("!32s32s")
LENGTHS = struct.Struct("!III")
LIMITS = {"package.tar.gz": payload.LIMIT, "signature": 64, "public.pem": 8192}
MACHINES = {"x86_64": 62, "aarch64": 183}
TIMEOUT = 120


def inspect(args, inputs):
    require(payload.sha(inputs["package.tar.gz"]) == args.sha256, "La huella del paquete no coincide.")
    info, _ = payload.review(inputs, args.trust_policy, args.profile, MACHINES[args.arch], args.validator)
    require(info["id"] == args.id and info["origin"] == args.origin,
            "Identificador o versión de partida incorrectos.")
    return info


def sync(directory):
    fd = os.open(directory, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def publish(args, inputs, signer):
    """Commit all three files together, never replacing even an empty directory."""
    output = args.output
    parent = output.parent
    meta = parent.lstat()
    require(output.name not in ("", ".", "..") and stat.S_ISDIR(meta.st_mode)
            and meta.st_uid == os.geteuid() and not meta.st_mode & 0o077,
            "Se requiere un directorio padre privado y propio.")
    with tempfile.TemporaryDirectory(dir=parent, prefix=".l400-ptf-") as stage:
        root = Path(stage) / "verified"
        root.mkdir(mode=0o700)
        for name in LIMITS:
            with (root / name).open("xb") as stream:
                os.fchmod(stream.fileno(), 0o600)
                stream.write(inputs[name])
                stream.flush()
                os.fsync(stream.fileno())
        sync(root)
        signature.check_policy(args.trust_policy, signer)
        rename = getattr(ctypes.CDLL(None, use_errno=True), "renameat2", None)
        require(rename is not None, "Se requiere renameat2 de Linux.")
        # AT_FDCWD, RENAME_NOREPLACE. A non-atomic fallback could lose a prior package.
        if rename(-100, os.fsencode(root), -100, os.fsencode(output), 1):
            raise OSError(ctypes.get_errno(), "No se publicó el paquete")
        sync(Path(stage))
    sync(parent)


def credentials(path, private=False):
    with signature.regular_input(path, 65536, private=private) as stream:
        meta = os.fstat(stream.fileno())
        require(meta.st_uid in (os.geteuid(), 0) and not meta.st_mode & 0o022,
                "Se necesitan credenciales protegidas.")
        return stream.read(65537)


def context(args):
    server = args.action == "serve"
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER if server else ssl.PROTOCOL_TLS_CLIENT)
    ctx.minimum_version = ssl.TLSVersion.TLSv1_3
    ctx.verify_mode = ssl.CERT_REQUIRED
    ctx.verify_flags |= ssl.VERIFY_X509_STRICT
    ctx.set_alpn_protocols([PROTOCOL])
    if server:
        ctx.num_tickets = 0
    else:
        ctx.hostname_checks_common_name = False
    ctx.load_verify_locations(cadata=credentials(args.ca).decode("ascii"))
    with tempfile.TemporaryDirectory(prefix="l400-identity-") as tmp:
        cert, key = Path(tmp) / "cert", Path(tmp) / "key"
        cert.write_bytes(credentials(args.cert))
        key.write_bytes(credentials(args.key, private=True))
        ctx.load_cert_chain(cert, key, password=b"")  # Never prompt on a service channel.
    return ctx


def peer(stream, fingerprint):
    require(stream.selected_alpn_protocol() == PROTOCOL
            and payload.sha(stream.getpeercert(binary_form=True)) == fingerprint,
            "Identidad TLS o protocolo SERVICE incorrectos.")


def exact(stream, length, deadline):
    result = bytearray()
    while len(result) < length:
        left = deadline - time.monotonic()
        require(left > 0, "Tiempo de transferencia agotado.")
        stream.settimeout(left)
        block = stream.recv(min(length - len(result), 1024 * 1024))
        require(block, "Transferencia PTF incompleta.")
        result.extend(block)
    return bytes(result)


def request(args):
    return REQUEST.pack(args.id.encode("ascii"), bytes.fromhex(args.sha256))


def send(stream, args, inputs, info):
    peer(stream, args.peer_sha256)
    require(exact(stream, REQUEST.size, time.monotonic() + TIMEOUT) == request(args),
            "La solicitud no corresponde a la oferta.")
    # The operator may revoke a signing key while waiting for a connection.
    signature.check_policy(args.trust_policy, info["signer"])
    stream.sendall(LENGTHS.pack(*(len(inputs[name]) for name in LIMITS)))
    for name in LIMITS:
        stream.sendall(inputs[name])


def receive(stream, args):
    peer(stream, args.peer_sha256)
    stream.sendall(request(args))
    deadline = time.monotonic() + TIMEOUT
    sizes = LENGTHS.unpack(exact(stream, LENGTHS.size, deadline))
    require(sizes[1] == 64 and all(0 < n <= limit for n, limit in zip(sizes, LIMITS.values())),
            "Tamaños PTF incorrectos.")
    inputs = {name: exact(stream, n, deadline) for name, n in zip(LIMITS, sizes)}
    require(not stream.recv(1), "Sobran bytes tras la transferencia.")
    return inputs


def transfer(args, inputs=None, info=None):
    ctx = context(args)
    addr = ipaddress.ip_address(args.address)
    require(not addr.is_unspecified and not addr.is_multicast and 1024 <= args.port <= 65535,
            "Dirección o puerto SERVICE inválidos.")
    endpoint = (str(addr), args.port)
    server = args.action == "serve"
    if server:
        family = socket.AF_INET if addr.version == 4 else socket.AF_INET6
        with socket.socket(family, socket.SOCK_STREAM) as listener:
            listener.settimeout(TIMEOUT)
            listener.bind(endpoint)
            listener.listen(1)
            print("SERVICE READY", file=sys.stderr, flush=True)
            connection, _ = listener.accept()
    else:
        connection = socket.create_connection(endpoint, timeout=TIMEOUT)
    with connection:
        connection.settimeout(TIMEOUT)
        hostname = None if server else str(addr)
        with ctx.wrap_socket(connection, server_side=server, server_hostname=hostname,
                             suppress_ragged_eofs=False) as stream:
            if server:
                send(stream, args, inputs, info)
            else:
                inputs = receive(stream, args)
            stream.unwrap().close()
    return inputs


def process(args):
    payload.check_id(args.id)
    payload.check_hash(args.sha256)
    payload.version(args.origin)
    if args.action != "copy":
        payload.check_hash(args.peer_sha256)
    if args.action == "fetch":
        inputs = transfer(args)
    else:
        require(stat.S_ISDIR(args.source.lstat().st_mode), "Directorio PTF incorrecto.")
        inputs = payload.from_volume(args.source)
    info = inspect(args, inputs)
    if args.action == "serve":
        transfer(args, inputs, info)
    else:
        publish(args, inputs, info["signer"])
    return dict(action=args.action, id=info["id"], origin=info["origin"], target=info["target"],
                sha256=args.sha256, signer=info["signer"], profile=args.profile, arch=args.arch,
                peer_sha256=getattr(args, "peer_sha256", None), application="NOT_AUTHORIZED")


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(prog="l400-ptf-server", description=__doc__, allow_abbrev=False)
    commands = parser.add_subparsers(dest="action", required=True)
    for action in ("copy", "serve", "fetch"):
        cmd = commands.add_parser(action, allow_abbrev=False)
        fields = {"id": str, "origin": str, "sha256": str, "trust-policy": Path}
        if action != "fetch":
            fields["source"] = Path
        if action != "serve":
            fields["output"] = Path
        if action != "copy":
            fields.update({"ca": Path, "cert": Path, "key": Path, "peer-sha256": str,
                           "address": str, "port": int})
        for field, kind in fields.items():
            cmd.add_argument("--" + field, type=kind, required=True, action=signature.UniquePath)
        cmd.add_argument("--arch", choices=MACHINES, required=True, action=signature.UniquePath)
        cmd.add_argument("--profile", choices=("full", "degraded", "dev"), required=True,
                         action=signature.UniquePath)
        cmd.add_argument("--validator", type=Path, action=signature.UniquePath)
    args = parser.parse_args()
    try:
        if args.validator is None:
            args.validator = Path(sys.argv[0]).resolve(strict=True).with_name("l400-ptf-create")
        receipt = process(args)
    except FileExistsError:
        parser.exit(1, "El destino ya existe. Elija un nombre nuevo y compruebe la entrega anterior.\n")
    except (TimeoutError, subprocess.TimeoutExpired):
        parser.exit(1, "Se agotó el tiempo. Compruebe el destino antes de iniciar otra transferencia.\n")
    except ssl.SSLError:
        parser.exit(1, "Fallo TLS. Revise certificados, roles, CA, direcciones y vigencia.\n")
    except (ValueError, KeyError, OSError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"SERVICE rechazado ({type(error).__name__}). Revise identidad, política y paquete.\n")
    print(json.dumps(receipt, sort_keys=True))
