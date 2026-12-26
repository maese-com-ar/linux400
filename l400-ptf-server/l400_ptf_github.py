# SPDX-License-Identifier: MIT OR Apache-2.0
"""One independently verified PTF per GitHub release. No implicit 'latest'."""
import re
import sys

import l400_ptf_payload as payload
import l400_ptf_signature as signature
from l400_github_http import GitHub, NotFound, REPOSITORY
from l400_system_image import require


def validate(args):
    payload.check_upgrade(args.origin, args.target)
    if args.action == "github-publish":
        require(args.token_file is not None, "Publishing a PTF requires a GitHub token file.")
        require(re.fullmatch("[0-9a-f]{40}", args.commit), "Se requiere el SHA completo del commit.")


def tag_for(args):
    return f"ptf-{args.id}-{args.origin}-{args.target}-{args.profile}-{args.arch}"


def release_id(release, tag, *, draft):
    require(isinstance(release, dict) and release.get("tag_name") == tag
            and release.get("draft") is draft and release.get("prerelease") is False
            and type(release.get("id")) is int and release["id"] > 0,
            "Identidad o estado de release inválido.")
    return release["id"]


def assets(client, number):
    # Asking for more than the three expected files also catches extra assets.
    rows = client.api("GET", f"/releases/{number}/assets?per_page=100")
    require(isinstance(rows, list) and len(rows) == len(payload.LIMITS),
            "Se requieren exactamente tres archivos.")
    index = {}
    for row in rows:
        require(isinstance(row, dict), "Metadatos de archivo inválidos.")
        name, size = row.get("name"), row.get("size")
        require(isinstance(name, str) and name in payload.LIMITS and name not in index
                and row.get("state") == "uploaded" and type(row.get("id")) is int and row["id"] > 0
                and type(size) is int and 0 < size <= min(signature.MAX_PTF_FILE, payload.LIMITS[name])
                and (name != "signature" or size == 64), "Archivo PTF inesperado.")
        index[name] = row
    require(len({row["id"] for row in rows}) == len(rows), "Identidad de archivo duplicada.")
    return index


def download(client, name, row):
    data = client.download(row["id"], row["size"], payload.LIMITS[name])
    require(len(data) == row["size"] and row.get("digest") in (None, "sha256:" + payload.sha(data)),
            "Contenido de archivo incorrecto.")
    return data


def asset_identity(index):
    # A read can change download_count. Only compare the immutable asset fields.
    return {name: (row["id"], row["size"], row.get("digest")) for name, row in index.items()}


def receipt(tag, number, index):
    return dict(repository=REPOSITORY.removeprefix("/repos/"), tag=tag, release_id=number,
                asset_ids={name: row["id"] for name, row in index.items()})


def fetch(args):
    client = GitHub(args.token_file)
    tag = tag_for(args)
    number = release_id(client.api("GET", f"/releases/tags/{tag}"), tag, draft=False)
    index = assets(client, number)
    # The caller authenticates the exact bytes with the independent local policy.
    inputs = {name: download(client, name, row) for name, row in index.items()}
    return inputs, receipt(tag, number, index)


def require_missing(client, path):
    try:
        client.api("GET", path)
    except NotFound:
        return
    raise ValueError("El tag o la release ya existe.")


def require_unused(client, tag):
    require_missing(client, f"/git/ref/tags/{tag}")
    require_missing(client, f"/releases/tags/{tag}")
    # A draft can exist before its ref and is absent from the by-tag endpoint.
    for page in range(1, 101):
        rows = client.api("GET", f"/releases?per_page=100&page={page}")
        require(isinstance(rows, list) and len(rows) <= 100, "Listado de releases inválido.")
        for row in rows:
            require(isinstance(row, dict) and isinstance(row.get("tag_name"), str)
                    and row["tag_name"] != tag, "Release o borrador ya existente.")
        if len(rows) < 100:
            return
    raise ValueError("No se pudo comprobar el listado completo de releases.")


def publish(args, inputs, signer):
    # Called after validating the signed package and installability, before any write.
    client = GitHub(args.token_file)
    tag = tag_for(args)
    require_unused(client, tag)
    signature.check_policy(args.trust_policy, signer)
    draft = client.api("POST", "/releases", dict(tag_name=tag, target_commitish=args.commit,
                                                name=tag, draft=True, prerelease=False))
    number = release_id(draft, tag, draft=True)
    try:
        require(draft.get("target_commitish") == args.commit, "Commit inesperado.")
        uploaded = {}
        for name, data in inputs.items():
            row = client.upload(number, name, data)
            require(isinstance(row, dict) and row.get("name") == name and row.get("state") == "uploaded"
                    and row.get("size") == len(data), "Recibo de subida inválido.")
            uploaded[name] = row.get("id")
        index = assets(client, number)
        for name, row in index.items():
            require(row["id"] == uploaded[name] and download(client, name, row) == inputs[name],
                    "El borrador difiere del PTF verificado.")
        # Recheck mutable state after the transfer, immediately before publishing.
        current = client.api("GET", f"/releases/{number}")
        require(release_id(current, tag, draft=True) == number
                and current.get("target_commitish") == args.commit, "Cambió el borrador.")
        require(asset_identity(assets(client, number)) == asset_identity(index),
                "Cambiaron los archivos del borrador.")
        require_missing(client, f"/git/ref/tags/{tag}")
        signature.check_policy(args.trust_policy, signer)
        result = client.api("PATCH", f"/releases/{number}", dict(draft=False, make_latest="false"))
        require(release_id(result, tag, draft=False) == number, "Publicación inesperada.")
        require(asset_identity(assets(client, number)) == asset_identity(index),
                "La publicación difiere del borrador comprobado.")
        ref = client.api("GET", f"/git/ref/tags/{tag}")
        obj = ref.get("object") if isinstance(ref, dict) else None
        require(isinstance(obj, dict) and obj.get("type") == "commit" and obj.get("sha") == args.commit,
                "El tag no identifica el commit solicitado.")
    except (ValueError, OSError):
        print(f"Revisá la release {number} ({tag}) antes de reintentar.", file=sys.stderr)
        raise
    return dict(commit=args.commit, **receipt(tag, number, index))
