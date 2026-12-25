# SPDX-License-Identifier: MIT OR Apache-2.0
"""Shared TLS and atomic publication for one-shot maintenance transfers."""
from contextlib import contextmanager
import ctypes
import hashlib
import ipaddress
import os
from pathlib import Path
import socket
import ssl
import stat
import sys
import tempfile
import time

import l400_ptf_signature as signature
from l400_system_image import require

TIMEOUT = 120


def publish_exclusive(source, output):
    rename = getattr(ctypes.CDLL(None, use_errno=True), "renameat2", None)
    require(rename is not None, "Se requiere renameat2 de Linux.")
    # AT_FDCWD, RENAME_NOREPLACE. A non-atomic fallback could lose a prior package.
    if rename(-100, os.fsencode(source), -100, os.fsencode(output), 1):
        raise OSError(ctypes.get_errno(), "No se publicó la entrega")


def credentials(path, private=False):
    with signature.regular_input(path, 65536, private=private) as stream:
        meta = os.fstat(stream.fileno())
        require(meta.st_uid in (os.geteuid(), 0) and not meta.st_mode & 0o022,
                "Se necesitan credenciales protegidas.")
        return stream.read(65537)


def context(args, protocol):
    server = args.action == "serve"
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER if server else ssl.PROTOCOL_TLS_CLIENT)
    ctx.minimum_version = ssl.TLSVersion.TLSv1_3
    ctx.verify_mode = ssl.CERT_REQUIRED
    ctx.verify_flags |= ssl.VERIFY_X509_STRICT
    ctx.set_alpn_protocols([protocol])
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


def peer(stream, fingerprint, protocol):
    require(stream.selected_alpn_protocol() == protocol
            and hashlib.sha256(stream.getpeercert(binary_form=True)).hexdigest() == fingerprint,
            "Identidad TLS o protocolo SERVICE incorrectos.")


def exact(stream, length, deadline):
    result = bytearray()
    while len(result) < length:
        left = deadline - time.monotonic()
        require(left > 0, "Tiempo de transferencia agotado.")
        stream.settimeout(left)
        block = stream.recv(min(length - len(result), 1024 * 1024))
        require(block, "Transferencia incompleta.")
        result.extend(block)
    return bytes(result)


@contextmanager
def channel(args, protocol):
    ctx = context(args, protocol)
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
            peer(stream, args.peer_sha256, protocol)
            yield stream
            stream.settimeout(TIMEOUT)
            stream.unwrap().close()
