#!/bin/sh
# One foreground service supervised by the installed BusyBox init.
set -eu
umask 077
export PATH=/usr/local/sbin:/usr/local/bin:/opt/l400/bin:/usr/sbin:/usr/bin:/sbin:/bin
export L400_ROOT=/l400 L400_RUN_DIR=/run/l400
unset L400_RUNTIME_FD L400_RUNTIME_SOCKET

if [ "$(cat /run/l400/boot-mode)" != installed ] || [ ! -f /etc/l400/installed ]; then
    exit 1
fi
if [ "${1:-}" = stop ] && [ "$(cat /etc/l400/installed)" = installed-pg19 ]; then
    exec /usr/bin/python3 -I /opt/l400/scripts/runtime/l400_installed_database.py stop
fi
if [ ! -f /etc/l400/catalog.zfs ] &&
   { [ ! -d /l400/QSYS ] || [ ! -d /l400/QGPL ] || [ ! -d /l400/QUSRSYS ]; }; then
    echo 'Linux/400: falta el catálogo o el montaje instalado.' >&2
    exit 1
fi

case "$(cat /etc/l400/installed)" in
    installed-pg19)
        exec /usr/bin/python3 -I /opt/l400/scripts/runtime/l400_installed_database.py serve \
            </dev/null >>/run/l400/runtime.log 2>&1 ;;
    installed)
        # Older media used an explicitly configured, external database.
        [ ! -e /etc/l400/postgres.id ] && [ ! -e /var/lib/l400/pg19 ] || exit 1 ;;
    *) echo 'Linux/400: tipo de instalación inválido.' >&2; exit 1 ;;
esac

# Runtime validates directory ownership, exclusive root lease and stale sockets.
set -- --root /l400 --socket /run/l400/runtime.sock --require-command-catalog
case "$(cat /opt/l400/profile)" in
    artifact_profile=full) set -- "$@" --kernel-status /run/l400/loader-status ;;
    artifact_profile=dev|artifact_profile=degraded) ;;
    *) echo 'Linux/400: perfil de instalación inválido.' >&2; exit 1 ;;
esac

# Preserve the explicit PostgreSQL choice even when invalid or unavailable.
# Rust enforces local Unix transport, service ownership and private permissions.
for config in /etc/l400/database.conf /etc/l400/toolchain.json; do
    if [ -e "$config" ] || [ -L "$config" ]; then
        if [ -L "$config" ] || [ ! -f "$config" ]; then
            echo "Linux/400: configuración inválida: $config" >&2
            exit 1
        fi
        case "$config" in
            */database.conf) set -- "$@" --database-config "$config" ;;
            */toolchain.json) set -- "$@" --toolchain-config "$config" ;;
        esac
    fi
done
exec /opt/l400/bin/l400-runtime "$@" </dev/null >>/run/l400/runtime.log 2>&1
