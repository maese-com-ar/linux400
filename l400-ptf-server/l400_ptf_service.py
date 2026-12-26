# SPDX-License-Identifier: MIT OR Apache-2.0
"""Transfer a pinned, signed Linux/400 PTF via GitHub Releases, locally or via mutual TLS."""
import argparse
import json
import os
from pathlib import Path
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
import l400_ptf_github as github
from l400_system_image import require, sync_directory as sync
from l400_transfer import TIMEOUT, channel, exact, publish_exclusive

PROTOCOL = "l400-ptf/1"
REQUEST = struct.Struct("!32s32s")
LENGTHS = struct.Struct("!III")
LIMITS = payload.LIMITS
MACHINES = {"x86_64": 62, "aarch64": 183}


def inspect(args, inputs):
    require(payload.sha(inputs["package.tar.gz"]) == args.sha256, "La huella del paquete no coincide.")
    info, _ = payload.review(inputs, args.trust_policy, args.profile, MACHINES[args.arch], args.validator)
    require(info["id"] == args.id and info["origin"] == args.origin,
            "Identificador o versión de partida incorrectos.")
    return info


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
        publish_exclusive(root, output)
        sync(Path(stage))
    sync(parent)


def request(args):
    return REQUEST.pack(args.id.encode("ascii"), bytes.fromhex(args.sha256))


def send(stream, args, inputs, info):
    require(exact(stream, REQUEST.size, time.monotonic() + TIMEOUT) == request(args),
            "La solicitud no corresponde a la oferta.")
    # The operator may revoke a signing key while waiting for a connection.
    signature.check_policy(args.trust_policy, info["signer"])
    stream.sendall(LENGTHS.pack(*(len(inputs[name]) for name in LIMITS)))
    for name in LIMITS:
        stream.sendall(inputs[name])


def receive(stream, args):
    stream.sendall(request(args))
    deadline = time.monotonic() + TIMEOUT
    sizes = LENGTHS.unpack(exact(stream, LENGTHS.size, deadline))
    require(sizes[1] == 64 and all(0 < n <= limit for n, limit in zip(sizes, LIMITS.values())),
            "Tamaños PTF incorrectos.")
    inputs = {name: exact(stream, n, deadline) for name, n in zip(LIMITS, sizes)}
    require(not stream.recv(1), "Sobran bytes tras la transferencia.")
    return inputs


def transfer(args, inputs=None, info=None):
    with channel(args, PROTOCOL) as stream:
        if args.action == "serve":
            send(stream, args, inputs, info)
        else:
            inputs = receive(stream, args)
    return inputs


def process(args):
    payload.check_id(args.id)
    payload.check_hash(args.sha256)
    payload.version(args.origin)
    if args.action in ("serve", "fetch"):
        payload.check_hash(args.peer_sha256)
    remote = {}
    if args.action in ("github-fetch", "github-publish"):
        github.validate(args)
    if args.action == "fetch":
        inputs = transfer(args)
    elif args.action == "github-fetch":
        inputs, remote = github.fetch(args)
    else:
        require(stat.S_ISDIR(args.source.lstat().st_mode), "Directorio PTF incorrecto.")
        inputs = payload.from_volume(args.source)
    info = inspect(args, inputs)
    if args.action in ("github-fetch", "github-publish"):
        require(info["target"] == args.target, "Versión de destino incorrecta.")
    if args.action == "serve":
        transfer(args, inputs, info)
    elif args.action == "github-publish":
        remote = github.publish(args, inputs, info["signer"])
    else:
        publish(args, inputs, info["signer"])
    return dict(action=args.action, id=info["id"], origin=info["origin"], target=info["target"],
                sha256=args.sha256, signer=info["signer"], profile=args.profile, arch=args.arch,
                peer_sha256=getattr(args, "peer_sha256", None), application="NOT_AUTHORIZED", **remote)


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(prog="l400-ptf-server", description=__doc__, allow_abbrev=False)
    commands = parser.add_subparsers(dest="action", required=True)
    for action in ("copy", "serve", "fetch", "github-fetch", "github-publish"):
        cmd = commands.add_parser(action, allow_abbrev=False)
        fields = {"id": str, "origin": str, "sha256": str, "trust-policy": Path}
        if action in ("copy", "serve", "github-publish"):
            fields["source"] = Path
        if action in ("copy", "fetch", "github-fetch"):
            fields["output"] = Path
        if action in ("github-publish", "github-fetch"):
            fields["target"] = str
            cmd.add_argument("--token-file", type=Path, action=signature.UniquePath,
                             required=action == "github-publish",
                             help="Private mode 0600 GitHub token file. Public downloads default to anonymous access.")
            if action == "github-publish":
                fields["commit"] = str
        if action in ("serve", "fetch"):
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
