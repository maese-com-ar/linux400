#!/bin/sh
# l400-installer.sh - Waimanu Linux text installer for installation boot mode

set -eu

PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"
export PATH

fallback_shell="/bin/sh"

trap '' INT QUIT TSTP

if [ -n "${L400_INSTALLER_ACTIVE:-}" ]; then
    exec "${fallback_shell}"
fi
export L400_INSTALLER_ACTIVE=1

if [ "$(id -u)" -ne 0 ]; then
    echo "Waimanu Linux installer: root privileges required." >&2
    exec "${fallback_shell}"
fi

if [ ! -t 0 ] || [ ! -t 1 ]; then
    echo "Waimanu Linux installer: interactive console required." >&2
    exec "${fallback_shell}"
fi

clear_screen() {
    printf '\033[2J\033[H'
}

prepare_terminal() {
    stty sane 2>/dev/null || true
    export TERM="${TERM:-vt100}"
}

is_block_device() {
    [ -b "$1" ]
}

list_disks() {
    if command -v lsblk >/dev/null 2>&1; then
        lsblk -d -P -n -o PATH,SIZE,TYPE,MODEL 2>/dev/null | while IFS= read -r line; do
            path="$(printf '%s\n' "${line}" | sed -n 's/.*PATH="\([^"]*\)".*/\1/p')"
            size="$(printf '%s\n' "${line}" | sed -n 's/.*SIZE="\([^"]*\)".*/\1/p')"
            type="$(printf '%s\n' "${line}" | sed -n 's/.*TYPE="\([^"]*\)".*/\1/p')"
            model="$(printf '%s\n' "${line}" | sed -n 's/.*MODEL="\([^"]*\)".*/\1/p')"
            [ "${type}" = "disk" ] || continue
            printf '%s\t%s\t%s\n' "${path}" "${size}" "${model}"
        done
        return 0
    fi

    for dev in /dev/vd? /dev/sd? /dev/nvme?n1 /dev/mmcblk?; do
        [ -b "${dev}" ] || continue
        printf '%s\tunknown\t-\n' "${dev}"
    done
}

show_header() {
    clear_screen
    cat <<'EOF'
============================================================
 Waimanu Linux Installation Manager
============================================================

This installer will:
  1. Partition the target disk using GPT
  2. Create EFI and ext4 root partitions
  3. Copy the entire Waimanu Linux system
  4. Install the UEFI bootloader to boot without the ISO

WARNING: All data on the selected disk will be erased.
EOF
    printf '\n'
}

prompt_disk() {
    local selection=""

    while :; do
        # main captures stdout as the selected disk. Terminal UI must not be
        # captured into that value or hidden while read waits for the operator.
        show_header >&2
        echo "Detected disks:" >&2
        list_disks >&2 || true
        printf '\n' >&2
        printf 'Enter the target disk (e.g. /dev/vda) or type shell to exit: ' >&2
        IFS= read -r selection || return 1
        selection="$(printf '%s' "${selection}" | tr -d '[:space:]')"

        case "${selection}" in
            shell)
                # Return a control token; main execs the shell OUTSIDE the
                # command substitution, so its terminal output is not captured.
                printf '%s' shell
                return 0
                ;;
            "")
                ;;
            /dev/*)
                if is_block_device "${selection}"; then
                    printf '%s' "${selection}"
                    return 0
                fi
                ;;
        esac

        printf '\nInvalid disk. Press Enter to try again...' >&2
        IFS= read -r _ || return 1
    done
}

confirm_install() {
    local disk="$1"
    local confirmation=""

    printf '\nSelected target: %s\n' "${disk}"
    printf 'Type INSTALL to proceed with formatting: '
    IFS= read -r confirmation
    [ "${confirmation}" = "INSTALL" ]
}

finish_menu() {
    local action=""

    printf '\nInstallation complete.\n'
    printf 'Remove the ISO before the next boot.\n'
    printf '\nOptions: [R]eboot, [P]oweroff, [S]hell: '
    IFS= read -r action
    action="$(printf '%s' "${action}" | tr '[:lower:]' '[:upper:]')"

    case "${action}" in
        R|"")
            reboot -f || exec "${fallback_shell}"
            ;;
        P)
            poweroff -f || halt -f || exec "${fallback_shell}"
            ;;
        S)
            exec "${fallback_shell}"
            ;;
        *)
            finish_menu
            ;;
    esac
}

main() {
    local disk=""

    prepare_terminal
    disk="$(prompt_disk)" || return 1
    if [ "${disk}" = shell ]; then
        exec "${fallback_shell}"
    fi
    if ! confirm_install "${disk}"; then
        printf '\nInstallation canceled. Press Enter to return to disk selection...'
        IFS= read -r _
        unset L400_INSTALLER_ACTIVE
        exec "$0"
    fi

    printf '\nInstalling Waimanu Linux on %s...\n\n' "${disk}"
    if install-linux400 "${disk}"; then
        finish_menu
    fi

    printf '\nInstallation failed. Press Enter to open a support shell...'
    IFS= read -r _
    exec "${fallback_shell}"
}

main "$@"
