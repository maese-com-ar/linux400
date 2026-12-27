#!/bin/bash
# Package the validated distribution without ISO rescue tools.
# No pull, login, push, host mount or daemon configuration is performed here.
set -euo pipefail

L400_SRC_DIR="${L400_SRC_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
OUTPUT_DIR="${OUTPUT_DIR:-${L400_SRC_DIR}/output}"
ROOTFS_DIR="${ROOTFS_DIR:-${OUTPUT_DIR}/rootfs-build}"
# Optional numeric-owner tar exported by the same containerized rootfs builder.
# This avoids changing root-owned distribution files just to let a host read them.
ROOTFS_ARCHIVE="${ROOTFS_ARCHIVE:-}"
CONTAINER_IMAGE="${CONTAINER_IMAGE:-linux400:local-degraded}"
CONTAINER_CONTEXT="${CONTAINER_CONTEXT:-${OUTPUT_DIR}/container-build}"

CONTAINER_MODE="${CONTAINER_MODE:-runtime}"
case "$CONTAINER_MODE" in runtime|terminal) ;; *) echo 'Expected runtime or terminal' >&2; exit 2 ;; esac

if [[ -e "${CONTAINER_CONTEXT}" ]]; then
    echo 'ERROR: container context already exists; previous evidence preserved.' >&2
    exit 2
fi
# A marker alone is not installed/full acceptance. Require the distribution's
# real C/COBOL check as well as the binaries used by this image.
release=""
revision=""
image_labels=()
if [[ "$CONTAINER_MODE" == terminal ]]; then
    release="$(python3 -IB "${L400_SRC_DIR}/scripts/build/release_version.py")"
    image_labels=(--label "org.opencontainers.image.version=$release")
    if [[ -n "${L400_CONTAINER_REVISION:-}" ]]; then
        revision="$L400_CONTAINER_REVISION"
        [[ "$revision" =~ ^[0-9a-f]{40}$ && "$(git -C "$L400_SRC_DIR" rev-parse HEAD)" = "$revision" ]] || {
            echo 'ERROR: terminal image revision must identify the source checkout.' >&2
            exit 2
        }
        [[ -z "$(git -C "$L400_SRC_DIR" status --porcelain)" ]] || {
            echo 'ERROR: revision-labelled terminal images require clean sources.' >&2
            exit 2
        }
        image_labels+=(--label "org.opencontainers.image.revision=$revision")
    fi
fi
validate_rootfs() {
python3 -IB - "$1" "$2" "$release" "$revision" "$L400_SRC_DIR" <<'PY'
import json
import hashlib
import re
from pathlib import Path, PurePosixPath
import sys
import tarfile
root = Path(sys.argv[1])
archive = sys.argv[2]
if archive:
    archive_path = Path(archive)
    if archive_path.is_symlink() or not archive_path.is_file():
        raise SystemExit('ERROR: regular rootfs archive required.')
    stream = tarfile.open(archive_path, 'r:')
    members = {}
    for member in stream:
        name = PurePosixPath(member.name)
        if name.is_absolute() or '..' in name.parts or str(name) in members:
            raise SystemExit('ERROR: unsafe or duplicate rootfs archive path.')
        if sys.argv[3]:
            if member.uid or member.gid:
                raise SystemExit('ERROR: terminal archive must match all-root media ownership.')
            if (str(name) in ('etc/l400', 'root/.ssh') or str(name).startswith((
                    'etc/l400/', 'l400/', 'var/lib/l400/', 'root/.ssh/', 'etc/ssh/ssh_host_'))):
                raise SystemExit('ERROR: terminal archive contains private runtime state.')
        members[str(name)] = member
    def read(name, limit):
        member = members[name]
        if not member.isfile() or member.size > limit:
            raise SystemExit('ERROR: invalid packaged validation metadata.')
        return stream.extractfile(member).read().decode()
    def executable(name):
        member = members.get(name)
        return member and member.isfile() and member.mode & 0o111
    def digest(name):
        member = members[name]
        seen = set()
        # apk uses real hardlinks for GCC's target-prefixed driver alias.
        # Resolve only bounded, internal regular-file hardlinks; never extract.
        while member.islnk():
            target = PurePosixPath(member.linkname)
            if target.is_absolute() or '..' in target.parts or str(target) in seen or len(seen) >= 40:
                raise SystemExit('ERROR: unsafe attested archive hardlink.')
            seen.add(str(target))
            member = members[str(target)]
        if not member.isfile():
            raise SystemExit('ERROR: attested artifact must be a regular archive member.')
        value = hashlib.sha256()
        with stream.extractfile(member) as data:
            for chunk in iter(lambda: data.read(1024 * 1024), b''):
                value.update(chunk)
        return value.hexdigest()
else:
    def read(name, limit):
        path = root / name
        if path.stat().st_size > limit:
            raise SystemExit('ERROR: oversized validation metadata.')
        return path.read_text()
    def executable(name):
        path = root / name
        return path.is_file() and path.stat().st_mode & 0o111
    def digest(name):
        path = root / name
        if path.is_symlink() or not path.is_file():
            raise SystemExit('ERROR: attested artifact must be a regular packaged file.')
        value = hashlib.sha256()
        with path.open('rb') as data:
            for chunk in iter(lambda: data.read(1024 * 1024), b''):
                value.update(chunk)
        return value.hexdigest()
profile = read('opt/l400/profile', 128).strip()
if profile not in ('artifact_profile=dev', 'artifact_profile=degraded'):
    raise SystemExit('ERROR: ordinary containers support dev/degraded only, not full.')
release = sys.argv[3]
if release and (read('opt/l400/release-version', 128) != release + '\n'
                or read('opt/l400/base-version', 128) != release.split('-')[0] + '\n'):
    raise SystemExit('ERROR: terminal image version does not match the distribution.')
if release:
    name = 'usr/local/bin/l400-session'
    if archive:
        shell = members.get(name)
        safe = shell and shell.isfile() and shell.mode == 0o755
    else:
        shell = root / name
        safe = shell.is_file() and not shell.is_symlink() and shell.stat().st_mode & 0o7777 == 0o755
    if not safe:
        raise SystemExit('ERROR: SSH login requires the regular 0755 session script.')
# Check both distribution input paths and the frozen tar consumed by Docker.
for filename in ('LICENSE', 'NOTICE'):
    original = Path(sys.argv[5]) / filename
    name = 'usr/share/doc/linux400/' + filename
    if original.is_symlink() or not original.is_file() or not original.stat().st_size:
        raise SystemExit(f'ERROR: missing distribution notice source: {filename}')
    expected = original.read_bytes()
    if archive:
        file = members.get(name)
        valid = (file and file.isfile() and file.mode == 0o644 and file.size == len(expected)
                 and all(str(p) not in members or members[str(p)].isdir() for p in PurePosixPath(name).parents))
    else:
        file = root / name
        valid = (file.is_file() and file.resolve() == root.resolve() / name
                 and file.stat().st_mode & 0o7777 == 0o644 and file.stat().st_size == len(expected))
    if not valid or digest(name) != hashlib.sha256(expected).hexdigest():
        raise SystemExit(f'ERROR: missing or inconsistent distribution notice: {filename}')
if sys.argv[4] and json.loads(read('opt/l400/rpg/manifest.json', 1048576)).get('source_commit') != sys.argv[4]:
    raise SystemExit('ERROR: packaged toolchain and image revision differ.')
report = json.loads(read('opt/l400/toolchain-validation.json', 65536))
if report.get('result') != 'passed':
    raise SystemExit('ERROR: distribution toolchain validation has not passed.')
artifacts = report.get('artifacts', {})
required = {'/lib/l400/libl400.a', '/usr/include/l400_runtime.h', '/usr/include/l400-runtime.cpy',
            '/usr/include/l400_service_v1.h'}
required.update('/opt/l400/bin/' + name for name in ('c400c', 'cob400c', 'clc',
    'l400-pg-backup', 'l400-spool-backup', 'l400-dtaq-backup', 'l400-dtaara-backup', 'l400-message-backup'))
if not isinstance(artifacts, dict) or not required.issubset(artifacts) or not 13 <= len(artifacts) <= 64:
    raise SystemExit('ERROR: complete installed toolchain artifact hashes required.')
for name, expected in artifacts.items():
    path = PurePosixPath(name)
    if not path.is_absolute() or '..' in path.parts or not re.fullmatch(r'[0-9a-f]{64}', str(expected)):
        raise SystemExit('ERROR: invalid toolchain artifact evidence.')
    if digest(str(path).lstrip('/')) != expected:
        raise SystemExit(f'ERROR: stale toolchain artifact evidence: {name}')
for name in ('l400-bootstrap', 'l400-runtime', 'l400-session', 'os400-tui', 'l400cmd'):
    if not executable('opt/l400/bin/' + name):
        raise SystemExit(f'ERROR: required packaged binary missing: {name}')
PY
}
validate_rootfs "${ROOTFS_DIR}" "${ROOTFS_ARCHIVE}"
command -v docker >/dev/null
docker info --format '{{.ServerVersion}}' >/dev/null
mkdir -p "$(dirname "${CONTAINER_CONTEXT}")"
mkdir "${CONTAINER_CONTEXT}"
cp "${L400_SRC_DIR}/scripts/runtime/l400-container-entrypoint.sh" \
    "${CONTAINER_CONTEXT}/entrypoint.sh"
cp "${L400_SRC_DIR}/scripts/runtime/l400_container_preflight.py" \
    "${CONTAINER_CONTEXT}/preflight.py"
chmod 755 "${CONTAINER_CONTEXT}/entrypoint.sh"
# Rootfs originates from the distribution builder, not a running host or /l400.
if [[ -n "${ROOTFS_ARCHIVE}" ]]; then
    python3 -IB "$L400_SRC_DIR/scripts/build/container_policy.py" "$ROOTFS_ARCHIVE" "$CONTAINER_CONTEXT/rootfs.tar"
elif [[ "$CONTAINER_MODE" == terminal ]]; then
    python3 -IB "$L400_SRC_DIR/scripts/build/terminal_rootfs.py" "$ROOTFS_DIR" "$CONTAINER_CONTEXT/rootfs.tar"
else
    tar --numeric-owner --exclude='./usr/bin/age' --exclude='./usr/bin/age-*' -C "${ROOTFS_DIR}" -cf "${CONTAINER_CONTEXT}/rootfs.tar" .
fi
# Check the exact frozen input Docker will consume, not only the earlier source
# tree/archive. A failed second check preserves the context for investigation.
validate_rootfs "" "${CONTAINER_CONTEXT}/rootfs.tar"
python3 -IB - "$L400_SRC_DIR/scripts/build" "$CONTAINER_CONTEXT/rootfs.tar" <<'PYLAYER'
import sys
import tarfile
sys.path.insert(0, sys.argv[1])
from container_policy import inspect_layer
with tarfile.open(sys.argv[2], 'r:') as stream:
    inspect_layer(stream)
PYLAYER
cat > "${CONTAINER_CONTEXT}/Dockerfile" <<'EOF'
FROM scratch
ADD rootfs.tar /
COPY entrypoint.sh /opt/l400/container-entrypoint.sh
COPY preflight.py /opt/l400/container-preflight.py
# Only this fresh packaged image is tightened. Startup never chmods external
# mounted data into acceptance: unsafe existing/mounted roots remain rejected.
RUN chmod 0700 /l400 && mkdir -p /run/l400 && chmod 0700 /run/l400
ENV PATH=/opt/l400/bin:/usr/local/bin:/usr/bin:/bin \
    L400_ROOT=/l400 L400_RUN_DIR=/run/l400 TERM=vt100
LABEL org.opencontainers.image.title="Waimanu Linux® distribution · Development runtime" \
      org.opencontainers.image.description="User space for development. Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries."
STOPSIGNAL SIGTERM
ENTRYPOINT ["/opt/l400/container-entrypoint.sh"]
EOF
if [[ "$CONTAINER_MODE" = terminal ]]; then
    cp "${L400_SRC_DIR}"/scripts/runtime/{l400_container_terminal,l400_installed_database,l400_installed_access}.py "${CONTAINER_CONTEXT}/"
    cp "${L400_SRC_DIR}/scripts/build/Containerfile.terminal" "${CONTAINER_CONTEXT}/Dockerfile"
fi
docker build --network=none --pull=false "${image_labels[@]}" --tag "${CONTAINER_IMAGE}" "${CONTAINER_CONTEXT}"
docker image inspect "${CONTAINER_IMAGE}" > "${CONTAINER_CONTEXT}/image-inspect.json"
sha256sum "${CONTAINER_CONTEXT}/rootfs.tar" "${CONTAINER_CONTEXT}/entrypoint.sh" \
    "${CONTAINER_CONTEXT}/preflight.py" \
    > "${CONTAINER_CONTEXT}/inputs.sha256"
sha256sum "${CONTAINER_CONTEXT}/Dockerfile" "${CONTAINER_CONTEXT}"/*.py >> "${CONTAINER_CONTEXT}/inputs.sha256"
echo "Local dev/degraded image built: ${CONTAINER_IMAGE}"
echo 'Container execution and ISO boot must be validated separately; no release qualification claimed.'
