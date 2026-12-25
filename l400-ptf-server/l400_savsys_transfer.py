# SPDX-License-Identifier: MIT OR Apache-2.0
"""Move one previously verified, encrypted SAVSYS between trusted volumes."""
import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import ssl
import stat
import struct
import sys
import tempfile
import time

import l400_system_image as image
from l400_system_image import require
from l400_ptf_signature import UniquePath
from l400_transfer import TIMEOUT, channel, exact, publish_exclusive

SLOT = "linux400.savsys.age"
PROTOCOL = "l400-savsys/1"
OFFER = struct.Struct("!Q32s")
PREFIX = b"age-encryption.org/v1\n-> mlkem768x25519 "
CHUNK = 1024 * 1024


def volume(directory):
    meta = directory.lstat()
    require(directory.resolve(strict=True) == directory and stat.S_ISDIR(meta.st_mode)
            and meta.st_uid == os.geteuid() and not meta.st_mode & 0o022,
            "Se necesita un volumen propio de ruta absoluta sin escritura de terceros.")
    return directory / SLOT


def verify(stream, args):
    initial = image.snapshot_info(stream)
    stream.seek(0)
    require(initial[2] == args.size and stream.read(len(PREFIX)) == PREFIX,
            "Formato o longitud de copia incorrectos.")
    stream.seek(0)
    require(hashlib.file_digest(stream, "sha256").hexdigest() == args.sha256
            and initial == image.snapshot_info(stream), "Huella de copia incorrecta.")
    stream.seek(0)
    return initial


@contextmanager
def source(args):
    path = volume(args.volume)
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as stream:
        initial = verify(stream, args)

        def read(n):
            data = stream.read(n)
            require(len(data) == n and initial == image.snapshot_info(stream)
                    and os.path.samestat(os.fstat(fd), path.lstat()), "La copia cambió durante el envío.")
            return data

        yield read


@contextmanager
def destination(args):
    path = volume(args.output)
    require(not os.path.lexists(path), "El destino ya contiene una copia.")
    usage = os.statvfs(args.output)
    require(usage.f_bavail * usage.f_frsize >= args.size, "Espacio insuficiente para la copia.")
    with tempfile.TemporaryDirectory(prefix=".receiving-", dir=args.output) as work:
        stage = Path(work) / SLOT
        with stage.open("x+b") as stream:
            os.fchmod(stream.fileno(), 0o600)
            yield stream.write
            stream.flush()
            os.fsync(stream.fileno())
            verify(stream, args)
        require(volume(args.output) == path, "El volumen de destino cambió.")
        publish_exclusive(stage, path)
        image.sync_directory(work)
    image.sync_directory(args.output)


def transmit(args, read, write):
    digest = hashlib.sha256()
    left = args.size
    while left:
        n = min(left, CHUNK)
        data = read(n)
        require(len(data) == n, "Transferencia incompleta.")
        if left == args.size:
            require(data.startswith(PREFIX), "Se requiere una copia cifrada de SAVSYS.")
        digest.update(data)
        write(data)
        left -= n
    require(digest.hexdigest() == args.sha256, "La copia recibida no coincide.")


def receive(args, stream, offer, write):
    stream.sendall(offer)

    def get(n):
        return exact(stream, n, time.monotonic() + TIMEOUT)

    require(get(OFFER.size) == offer, "La oferta no coincide.")
    transmit(args, get, write)
    stream.settimeout(TIMEOUT)
    require(not stream.recv(1), "Contenido posterior a la copia.")


def process(args):
    require(len(PREFIX) < args.size < 2 * image.MAX_SIZE, "Tamaño de copia incorrecto.")
    for pin in (args.sha256, args.peer_sha256) if args.action != "copy" else (args.sha256,):
        require(re.fullmatch("[a-f0-9]{64}", pin), "Se requiere una huella SHA-256.")
    offer = OFFER.pack(args.size, bytes.fromhex(args.sha256))
    if args.action == "serve":
        with source(args) as read, channel(args, PROTOCOL) as stream:
            require(exact(stream, OFFER.size, time.monotonic() + TIMEOUT) == offer,
                    "La solicitud no corresponde a la oferta.")
            stream.settimeout(TIMEOUT)
            stream.sendall(offer)
            transmit(args, read, stream.sendall)
    elif args.action == "fetch":
        # No publication until authenticated TLS shutdown, readback and fsync.
        with destination(args) as write, channel(args, PROTOCOL) as stream:
            receive(args, stream, offer, write)
    else:
        with source(args) as read, destination(args) as write:
            transmit(args, read, write)
    return dict(action=args.action, sha256=args.sha256, size=args.size,
                peer_sha256=getattr(args, "peer_sha256", None),
                result="SENT" if args.action == "serve" else "COPIED", recovery="UNVERIFIED")


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(prog="l400-savsys-transfer", description=__doc__, allow_abbrev=False)
    commands = parser.add_subparsers(dest="action", required=True)
    for action in ("copy", "serve", "fetch"):
        cmd = commands.add_parser(action, allow_abbrev=False)
        fields = {"sha256": str, "size": int}
        if action != "fetch":
            fields["volume"] = Path
        if action != "serve":
            fields["output"] = Path
        if action != "copy":
            fields.update({"ca": Path, "cert": Path, "key": Path, "peer-sha256": str,
                           "address": str, "port": int})
        for name, kind in fields.items():
            cmd.add_argument("--" + name, type=kind, required=True, action=UniquePath)
    args = parser.parse_args()
    try:
        receipt = process(args)
    except FileExistsError:
        parser.exit(1, "Ya existe una copia. Revise el volumen y elija uno nuevo.\n")
    except ssl.SSLError:
        parser.exit(1, "Fallo TLS. Revise CA, certificados, direcciones y vigencia.\n")
    except (ValueError, OSError, OverflowError, RuntimeError) as error:
        parser.exit(1, f"Transferencia rechazada ({type(error).__name__}). Revise huellas, tamaños, "
                    "identidades y volúmenes antes de reintentar.\n")
    print(json.dumps(receipt, sort_keys=True))
