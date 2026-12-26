#!/bin/sh
# l400-session.sh - Lanza la TUI por defecto para sesiones interactivas del usuario qsecofr

set -eu

fallback_shell="/bin/sh"
os400_tui_bin="/usr/local/bin/os400-tui"
boot_mode=""
run_dir="${L400_RUN_DIR:-/run/l400}"

trap '' INT QUIT TSTP

export PATH="/usr/local/sbin:/usr/local/bin:/opt/l400/bin:/usr/sbin:/usr/bin:/sbin:/bin"
export L400_ROOT="${L400_ROOT:-/l400}"
export L400_LIB_PATH="${L400_LIB_PATH:-/lib/l400}"
export LIBRARY_PATH="/lib/l400${LIBRARY_PATH:+:$LIBRARY_PATH}"
export LD_LIBRARY_PATH="/lib/l400${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

# Resolve installed mode from system paths, independently of login environment.
installed=0
if [ -f /etc/l400/installed ] || [ "$(cat /run/l400/boot-mode 2>/dev/null || true)" = installed ]; then
    if [ ! -f /etc/l400/installed ] || [ "$(cat /run/l400/boot-mode)" != installed ]; then
        echo 'Waimanu Linux: instalación o montaje incompleto.' >&2
        exit 1
    fi
    installed=1
    unset L400_RUNTIME_FD
    export L400_ROOT=/l400 L400_RUN_DIR=/run/l400
    export L400_RUNTIME_SOCKET=/run/l400/runtime.sock L400_REQUIRE_RUNTIME=1
fi

# SSH and installed terminals never bootstrap a catalog or fall back to a shell.
if [ "$installed" = 1 ] || [ -n "${SSH_CONNECTION:-}${SSH_CLIENT:-}${SSH_ORIGINAL_COMMAND:-}" ]; then
    # A configured sshd invokes the login shell with this fixed ForceCommand.
    # An actual client command is still rejected below, even when identical.
    if [ "$installed" = 1 ] && [ -n "${SSH_CONNECTION:-}" ] &&
       [ "$#" = 2 ] && [ "$1" = -c ] && [ "$2" = /usr/local/bin/l400-session ]; then
        shift 2
    fi
    if [ "$#" -ne 0 ] || [ -n "${SSH_ORIGINAL_COMMAND:-}" ]; then
        echo "Waimanu Linux: esta conexión sólo admite la terminal del producto." >&2
        exit 1
    fi
    if [ ! -t 0 ] || [ ! -t 1 ]; then
        echo "Waimanu Linux: solicite una terminal interactiva para esta conexión." >&2
        exit 1
    fi
    if [ -n "${L400_TUI_ACTIVE:-}" ]; then
        echo "Waimanu Linux: la sesión del producto ya está activa." >&2
        exit 1
    fi
    if [ ! -x "${os400_tui_bin}" ] && [ -x /opt/l400/bin/os400-tui ]; then
        os400_tui_bin="/opt/l400/bin/os400-tui"
    fi
    if [ ! -x "${os400_tui_bin}" ]; then
        echo "Waimanu Linux: no se pudo iniciar la terminal del producto." >&2
        exit 1
    fi
    if [ "$installed" = 1 ]; then
        # BusyBox init starts the service independently of console/SSH logins.
        # The authenticated SESSION request remains mandatory inside the TUI.
        attempts=0
        while [ ! -S "$L400_RUNTIME_SOCKET" ] || [ -L "$L400_RUNTIME_SOCKET" ]; do
            if [ "$attempts" -ge 30 ]; then
                echo 'Waimanu Linux: servicio autenticado no disponible.' >&2
                exit 1
            fi
            sleep 1
            attempts=$((attempts + 1))
        done
    fi
    case "${TERM:-dumb}" in ""|dumb) export TERM=vt100 ;; esac
    stty sane 2>/dev/null || true
    case "$(stty size 2>/dev/null || true)" in
        ""|"0 "*|*" 0") stty rows 24 cols 80 2>/dev/null || true ;;
    esac
    export L400_TUI_ACTIVE=1
    # exec preserves the SSH UID and closes the connection on exit/failure.
    # L400_NO_TUI and local rescue options cannot select a shell here.
    if [ "$installed" = 1 ]; then
        if [ "$(id -u)" != 0 ]; then
            exec "${os400_tui_bin}" --account-terminal
        fi
        [ -z "${SSH_CONNECTION:-}${SSH_CLIENT:-}" ] || exit 1
    fi
    exec "${os400_tui_bin}"
fi

if [ -f /etc/profile.d/l400-env.sh ]; then
    # Carga el entorno Linux/400 incluso cuando busybox login invoca este script como shell.
    . /etc/profile.d/l400-env.sh
fi

if [ "$#" -gt 0 ]; then
    exec "${fallback_shell}" "$@"
fi

if [ -f "${run_dir}/boot-mode" ]; then
    boot_mode="$(cat "${run_dir}/boot-mode" 2>/dev/null || true)"
fi

# Explicit opt-in; installation/rescue/full images never start this fixture.
case " $(cat /proc/cmdline 2>/dev/null || true) " in
    *" l400.demo=postgres "*)
        if [ "${boot_mode}" = live ]; then
            exec /usr/local/bin/l400-live-demo
        fi
        ;;
esac

if [ -z "${L400_SKIP_BOOTSTRAP:-}" ]; then
    bootstrap_bin="/usr/local/bin/l400-bootstrap"
    if [ ! -x "${bootstrap_bin}" ] && [ -x /opt/l400/bin/l400-bootstrap ]; then
        bootstrap_bin="/opt/l400/bin/l400-bootstrap"
    fi
    if [ -x "${bootstrap_bin}" ]; then
        "${bootstrap_bin}" --quiet >/dev/null 2>&1 || \
            echo "Waimanu Linux: no se pudo inicializar el catalogo base." >&2
    fi
fi

case "${boot_mode}" in
    rescue)
        echo "=== Waimanu Linux Rescue Mode ==="
        echo "Opciones:"
        echo "  1) Montar /l400"
        echo "  2) Support report"
        echo "  3) Upgrade check"
        echo "  4) Guardar, verificar, restaurar o actualizar el sistema"
        echo "  5) Shell"
        echo "  6) Mantenimiento PTF firmado"
        echo ""
        printf "Seleccione una opción [1-6]: "
        read -r rescue_option

        case "${rescue_option}" in
            1)
                echo "Montando /l400..."
                if [ -x /usr/local/bin/l400-mount-l400 ]; then
                    /usr/local/bin/l400-mount-l400
                else
                    mount /l400 2>/dev/null || mount -a 2>/dev/null || true
                fi
                echo "Presione Enter para continuar..."
                read -r
                exec "${fallback_shell}"
                ;;
            2)
                echo "Generando support report..."
                if [ -x /usr/local/bin/l400-support-report ]; then
                    /usr/local/bin/l400-support-report
                else
                    echo "l400-support-report no disponible."
                    echo "Mostrando información básica:"
                    echo "Boot mode: ${boot_mode}"
                    cat /run/l400/boot-mode 2>/dev/null || echo "No boot-mode file"
                    echo "L400_ROOT: ${L400_ROOT:-/l400}"
                    ls -la /l400 2>/dev/null || echo "/l400 no existe o no está montado"
                fi
                echo "Presione Enter para continuar..."
                read -r
                exec "${fallback_shell}"
                ;;
            3)
                echo "Ejecutando upgrade check..."
                if [ -x /usr/local/bin/l400-upgrade-check ]; then
                    /usr/local/bin/l400-upgrade-check
                else
                    echo "l400-upgrade-check no disponible."
                fi
                echo "Presione Enter para continuar..."
                read -r
                exec "${fallback_shell}"
                ;;
            4)
                /usr/bin/python3 -I /opt/l400/scripts/runtime/l400_recovery.py || true
                echo "Presione Enter para continuar..."
                read -r
                exec /usr/local/bin/l400-session
                ;;
            6)
                /usr/bin/python3 -I /opt/l400/scripts/runtime/l400_service_ptf.py || true
                echo "Presione Enter para continuar..."
                read -r
                exec /usr/local/bin/l400-session
                ;;
            5)
                exec "${fallback_shell}"
                ;;
            *) exec /usr/local/bin/l400-session ;;
        esac
        ;;
esac

if [ -n "${L400_NO_TUI:-}" ]; then
    exec "${fallback_shell}"
fi

if [ ! -t 0 ] || [ ! -t 1 ]; then
    exec "${fallback_shell}"
fi

if [ -n "${SSH_ORIGINAL_COMMAND:-}" ]; then
    exec "${fallback_shell}"
fi

current_tty="$(tty 2>/dev/null || true)"
if [ "${TERM:-dumb}" = "dumb" ]; then
    case "${current_tty}" in
        /dev/ttyS*)
            export TERM="vt100"
            ;;
        /dev/tty*)
            export TERM="linux"
            ;;
        *)
            exec "${fallback_shell}"
            ;;
    esac
fi

if [ -n "${L400_TUI_ACTIVE:-}" ]; then
    exit 1
fi

if [ ! -x "${os400_tui_bin}" ] && [ -x /opt/l400/bin/os400-tui ]; then
    os400_tui_bin="/opt/l400/bin/os400-tui"
fi

# Serial consoles have no window-size negotiation; Linux starts them at 0x0.
# Preserve every usable size (including SSH/virtual consoles). Only supply the
# normal 80x24 fallback when dimensions are zero or unavailable. BusyBox stty
# rejects a zero-size terminal instead of printing "0 0" like GNU stty.
ensure_terminal_size() {
    terminal_size="$(stty size 2>/dev/null || true)"
    case "${terminal_size}" in
        ""|"0 "*|*" 0") stty rows 24 cols 80 2>/dev/null || true ;;
    esac
}

while true; do
    ensure_terminal_size
    stty sane 2>/dev/null || true

    if [ ! -x "${os400_tui_bin}" ]; then
        echo "Waimanu Linux: os400-tui no está disponible; reiniciando sesión Waimanu Linux." >&2
        sleep 1
        continue
    fi

    export L400_TUI_ACTIVE=1
    if "${os400_tui_bin}"; then
        unset L400_TUI_ACTIVE
        stty sane 2>/dev/null || true
        sleep 1
        continue
    fi

    unset L400_TUI_ACTIVE
    stty sane 2>/dev/null || true
    echo "Waimanu Linux: os400-tui terminó inesperadamente; reiniciando sesión Waimanu Linux." >&2
    sleep 1
done
