# SPDX-License-Identifier: MIT OR Apache-2.0
"""Bounded HTTPS requests for signed Linux/400 PTF release assets."""
from contextlib import closing
from http.client import HTTPException, HTTPSConnection
import io
import json
import os
from pathlib import Path
import re
import stat
import time
from urllib.parse import urlsplit

import l400_ptf_payload as payload
import l400_ptf_signature as signature
from l400_system_image import require

MAX_ASSET_BYTES = signature.MAX_PTF_FILE
API = "api.github.com"
UPLOADS = "uploads.github.com"
REPOSITORY = "/repos/maese-com-ar/linux400-releases"
ASSET_HOSTS = ("release-assets.githubusercontent.com", "objects.githubusercontent.com")
MAX_JSON = 2 * 1024 * 1024
TAG = r"[A-Za-z0-9_-][A-Za-z0-9._-]{0,199}"
ID = r"[1-9][0-9]{0,19}"


class NotFound(ValueError):
    """Only a missing GET resource. Other failures must never trigger creation."""


def _api_path(method, path):
    if method == "POST":
        return path == "/releases"
    if method == "PATCH":
        return re.fullmatch(rf"/releases/{ID}", path)
    if method == "GET":
        return re.fullmatch(
            rf"/(?:(?:releases/tags|git/ref/tags)/{TAG}|releases/{ID}|"
            rf"releases(?:/{ID}/assets)?(?:\?per_page=100(?:&page={ID})?)?)", path)
    return False


def _redirect(location):
    # A signed CDN URL is itself a credential. Never log it or follow a second hop.
    require(isinstance(location, str) and re.fullmatch(r"[!-~]{1,16384}", location)
            and "#" not in location and "\\" not in location, "Redirección inválida.")
    url = urlsplit(location)
    require(url.scheme == "https" and url.netloc in ASSET_HOSTS
            and url.path.startswith("/") and not url.path.startswith("//"), "Destino no permitido.")
    return url.netloc, url.path + ("?" + url.query if url.query else "")


def _read(response, limit, expected, deadline):
    headers = response.headers
    length = headers.get_all("Content-Length", [])
    encoding = headers.get_all("Transfer-Encoding", [])
    require(headers.get_all("Content-Encoding", []) in ([], ["identity"])
            and encoding in ([], ["chunked"]) and not (length and encoding),
            "Codificación de respuesta inválida.")
    if length:
        require(len(length) == 1 and re.fullmatch(r"[0-9]{1,10}", length[0])
                and 0 < int(length[0]) <= limit
                and (expected is None or int(length[0]) == expected), "Longitud de respuesta inválida.")
        expected = int(length[0])
    ceiling = expected if expected is not None else limit
    result = io.BytesIO()
    while True:
        block = response.read1(min(65536, ceiling + 1 - result.tell()))
        require(time.monotonic() < deadline, "Tiempo de recepción agotado.")
        if not block:
            break
        result.write(block)
        require(result.tell() <= ceiling, "Respuesta demasiado grande.")
    require(expected is None or result.tell() == expected, "Respuesta incompleta.")
    return result.getvalue()


def _unique(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs), "Campo JSON duplicado.")
    return result


class GitHub:
    def __init__(self, token_file: Path | None = None):
        # Public downloads never inherit credentials from the environment.
        self._token = None
        if token_file is None:
            return
        try:
            with signature.regular_input(token_file, 4096, private=True) as stream:
                require(stat.S_IMODE(os.fstat(stream.fileno()).st_mode) == 0o600, "Se requiere modo 0600.")
                raw = stream.read(4097)
            require(re.fullmatch(rb"[a-zA-Z0-9._-]{1,4096}(?:\r?\n)?", raw), "Token inválido.")
            self._token = raw.rstrip().decode("ascii")
        except (OSError, ValueError):
            raise ValueError("Se requiere un archivo de token GitHub privado y propio de modo 0600.") from None

    def _request(self, method, host, path, body=None, *, size=None):
        deadline = time.monotonic() + 120
        headers = {
            "User-Agent": "Linux400-PTF",
            "Accept": "application/octet-stream" if size else "application/vnd.github+json",
            "X-GitHub-Api-Version": "2026-03-10",
        }
        if self._token is not None:
            headers["Authorization"] = "Bearer " + self._token
        else:
            require(method == "GET", "Anonymous GitHub access is read-only.")
        if body is not None:
            headers["Content-Type"] = "application/octet-stream" if host == UPLOADS else "application/json"
        try:
            with closing(HTTPSConnection(host, timeout=30)) as conn:
                conn.request(method, REPOSITORY + path, body=body, headers=headers)
                with closing(conn.getresponse()) as response:
                    if response.status == 404 and method == "GET" and size is None:
                        raise NotFound("Recurso de GitHub no encontrado.")
                    if size is not None and response.status == 302:
                        locations = response.headers.get_all("Location", [])
                        require(len(locations) == 1, "Redirección inválida.")
                        cdn, target = _redirect(locations[0])
                    else:
                        require(response.status == (201 if method == "POST" else 200), "Solicitud rechazada.")
                        raw = _read(response, size or MAX_JSON, size, deadline)
                        if size is not None:
                            return raw
                        result = json.loads(raw.decode("utf-8"), object_pairs_hook=_unique)
                        require(isinstance(result, (dict, list)), "Respuesta GitHub inválida.")
                        return result
            with closing(HTTPSConnection(cdn, timeout=30)) as conn:
                conn.request("GET", target, headers={"User-Agent": "Linux400-PTF"})
                with closing(conn.getresponse()) as response:
                    require(response.status == 200, "Descarga rechazada.")
                    return _read(response, size, size, deadline)
        except NotFound:
            raise
        except (OSError, ValueError, HTTPException, RecursionError):
            raise ValueError("Solicitud de GitHub fallida o respuesta inválida.") from None

    def api(self, method: str, path: str, data: dict | None = None) -> dict | list:
        require(isinstance(path, str) and _api_path(method, path)
                and (data is None if method == "GET" else isinstance(data, dict)), "Solicitud GitHub inválida.")
        body = None if data is None else json.dumps(data, allow_nan=False).encode("utf-8")
        require(body is None or len(body) <= MAX_JSON, "Solicitud GitHub demasiado grande.")
        return self._request(method, API, path, body)

    def upload(self, release_id: int, name: str, content: bytes) -> dict:
        require(type(release_id) is int and 0 < release_id < 10**20
                and isinstance(name, str) and name in payload.LIMITS
                and type(content) is bytes and 0 < len(content) <= min(MAX_ASSET_BYTES, payload.LIMITS[name])
                and (name != "signature" or len(content) == 64), "Archivo de publicación inválido.")
        result = self._request("POST", UPLOADS, f"/releases/{release_id}/assets?name={name}", content)
        require(isinstance(result, dict), "Recibo de publicación inválido.")
        return result

    def download(self, asset_id: int, size: int, limit: int) -> bytes:
        require(type(asset_id) is int and 0 < asset_id < 10**20 and type(size) is int and type(limit) is int
                and 0 < size <= min(limit, payload.LIMIT, MAX_ASSET_BYTES), "Tamaño de descarga inválido.")
        return self._request("GET", API, f"/releases/assets/{asset_id}", size=size)
