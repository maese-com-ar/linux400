#!/bin/sh
# l400-console-autologin.sh - Automatic login for the Linux/400 console

login_user="qsecofr"
boot_mode=""
run_dir="${L400_RUN_DIR:-/run/l400}"

if [ -f "${run_dir}/boot-mode" ]; then
    boot_mode="$(cat "${run_dir}/boot-mode" 2>/dev/null || true)"
fi

case "${boot_mode}" in
    install)
        stty sane 2>/dev/null || true
        export TERM="${TERM:-vt100}"
        exec /usr/local/bin/l400-installer
        ;;
    installed)
        # Enter only the product sign-on. Never start a preauthenticated
        # administrator login (and never fall through to the live shell).
        [ -f /etc/l400/installed ] || exit 1
        export HOME=/home/qsecofr TERM="${TERM:-vt100}"
        cd "$HOME" || exit 1
        exec /usr/local/bin/l400-session
        exit 1
        ;;
    rescue)
        login_user="qsecofr"
        ;;
esac

exec /bin/busybox login -f "${login_user}"
