#!/bin/sh
# l400-support-report.sh - Reporte y clasificación de capacidades de plataforma Linux/400

set -eu

run_dir="${L400_RUN_DIR:-/run/l400}"
l400_root="${L400_ROOT:-/l400}"
output_path="${run_dir}/support-profile"
write_output=0

while [ "$#" -gt 0 ]; do
    case "$1" in
        --write)
            write_output=1
            ;;
        --output)
            shift
            output_path="${1:?missing output path}"
            ;;
        *)
            echo "ERROR: argumento no soportado: $1" >&2
            exit 1
            ;;
    esac
    shift
done

helper="$(command -v l400-loader || true)"
if [ -z "${helper}" ] && [ -x /opt/l400/bin/l400-loader ]; then
    helper=/opt/l400/bin/l400-loader
fi
status_report=""
if [ -n "${helper}" ]; then
    # Exactly one read-only invocation. Never fall back to trusting raw bytes.
    status_report="$("${helper}" --status-report --catalog-root "${l400_root}" 2>/dev/null)" || status_report=""
fi
status_field() {
    printf '%s\n' "${status_report}" | awk -v key="$1" '
        index($0,key "=")==1 {seen++; value=substr($0,length(key)+2)}
        END {if (seen==1) print value; else exit 1}'
}
if [ "$(status_field support_status_format || true)" != 1 ]; then
    status_report=""
fi
loader_mode="$(status_field loader_mode || true)"
loader_phase="$(status_field loader_phase || true)"
loader_protection="$(status_field loader_protection_active || true)"
loader_hooks="$(status_field loader_hooks || true)"
loader_policy_version="$(status_field loader_policy_version || true)"
loader_runtime_version="$(status_field loader_runtime_version || true)"
loader_ebpf_version="$(status_field loader_ebpf_version || true)"
loader_bpf_sha256="$(status_field loader_bpf_sha256 || true)"
loader_effective_mode="$(status_field loader_effective_mode || true)"
loader_known_gaps="$(status_field loader_known_gaps || true)"
loader_error="$(status_field loader_error || true)"
loader_available="$(status_field loader_status_available || true)"
loader_status_trusted="$(status_field loader_status_trusted || true)"
loader_status_error="$(status_field loader_status_error || true)"
loader_catalog_ok="$(status_field loader_catalog_ok || true)"
loader_full_permitted="$(status_field loader_full_permitted || true)"
expected_policy_version="$(status_field expected_policy_version || true)"
expected_hooks="$(status_field expected_hooks || true)"
boot_mode="$(cat "${run_dir}/boot-mode" 2>/dev/null || true)"
ptf_version=unknown
ptf_count=unknown
level=/run/l400/ptf-level
if [ "$boot_mode" = installed ] && [ "$run_dir" = /run/l400 ] && [ -f "$level" ] &&
   [ ! -L "$level" ] && [ "$(stat -c '%u/%a/%h' "$level" 2>/dev/null)" = 0/644/1 ]; then
    boot_id="$(cat /proc/sys/kernel/random/boot_id)"
    summary="$(awk -v boot="$boot_id" '
        NF != 4 { bad=1 }
        NR == 1 { if ($1 != "L400PTF1" || $2 != boot || $4 !~ /^[0-9]+\.[0-9]+\.[0-9]+$/) bad=1
                  current=$3; expected=$4; next }
        { if ($2 != current) bad=1; current=$3 }
        END { if (!bad && current==expected && NR>=1 && NR<=129) print expected, NR-1 }
    ' "$level" 2>/dev/null || true)"
    if [ -n "$summary" ]; then
        ptf_version=${summary% *}
        ptf_count=${summary#* }
    fi
fi

kernel_release="$(uname -r)"
kernel_minimum_ok="$(printf '%s\n' "${kernel_release}" | awk -F '[.-]' '
    { print ($1 ~ /^[0-9]+$/ && $2 ~ /^[0-9]+$/ && ($1+0>6 || ($1+0==6 && $2+0>=11))) ? "yes" : "no" }')"
arch="$(uname -m)"

cgroup_v2="no"
[ -f /sys/fs/cgroup/cgroup.controllers ] && cgroup_v2="yes"

btf_vmlinux="no"
[ -f /sys/kernel/btf/vmlinux ] && btf_vmlinux="yes"

bpf_lsm="no"
if [ -f /sys/kernel/security/lsm ] && grep -qw bpf /sys/kernel/security/lsm 2>/dev/null; then
    bpf_lsm="yes"
fi

lam_tbi="unknown"
case "${arch}" in
    x86_64)
        if grep -qw lam /proc/cpuinfo 2>/dev/null; then
            lam_tbi="yes"
        else
            lam_tbi="no"
        fi
        ;;
    aarch64)
        lam_tbi="unknown"
        ;;
esac

zfs_tools="no"
if command -v zfs >/dev/null 2>&1 && command -v zpool >/dev/null 2>&1; then
    zfs_tools="yes"
fi

zfs_xattr_sa="unknown"
zfs_dataset=""
l400_root_exists="no"
l400_root_source="unknown"
l400_root_fstype="unknown"
l400_root_backend="missing"
l400_root_persistent="unknown"

if [ -d "${l400_root}" ]; then
    l400_root_exists="yes"
    l400_root_source="$(df -P "${l400_root}" 2>/dev/null | awk 'NR==2 {print $1}')"
    l400_root_fstype="$(df -PT "${l400_root}" 2>/dev/null | awk 'NR==2 {print $2}')"
    l400_root_source="${l400_root_source:-unknown}"
    l400_root_fstype="${l400_root_fstype:-unknown}"

    case "${l400_root_fstype}" in
        zfs)
            l400_root_backend="zfs"
            l400_root_persistent="yes"
            ;;
        tmpfs|ramfs)
            l400_root_backend="${l400_root_fstype}"
            l400_root_persistent="no"
            ;;
        overlay|aufs)
            l400_root_backend="${l400_root_fstype}"
            l400_root_persistent="no"
            ;;
        unknown)
            l400_root_backend="unknown"
            l400_root_persistent="unknown"
            ;;
        *)
            l400_root_backend="${l400_root_fstype}"
            l400_root_persistent="yes"
            ;;
    esac
fi

if [ "${zfs_tools}" = "yes" ] && [ "${l400_root_fstype}" = "zfs" ]; then
    zfs_dataset="${l400_root_source}"
    if [ -n "${zfs_dataset}" ] && zfs_xattr_value="$(zfs get -H -o value xattr "${zfs_dataset}" 2>/dev/null)"; then
        if [ "${zfs_xattr_value}" = "sa" ]; then
            zfs_xattr_sa="yes"
        else
            zfs_xattr_sa="no"
        fi
    fi
fi

loader_hooks_ok="$(status_field loader_hooks_ok || true)"
loader_policy_ok="$(status_field loader_policy_ok || true)"
phase3_enforcement_ready="no"
# A matching descriptor can be useful even when the source is not trusted.
# Reject stale helper contracts and inconsistent/partial positive observations.
if [ "${loader_hooks_ok}" != yes ] || [ -z "${expected_hooks}" ] || [ "${expected_hooks}" = unknown ] ||
   [ "${loader_hooks}" != "${expected_hooks}" ]; then
    loader_hooks_ok=no
fi
if [ "${loader_policy_ok}" != yes ] || [ "${expected_policy_version}" != v2.9 ] ||
   [ "${loader_policy_version}" != "${expected_policy_version}" ]; then
    loader_policy_ok=no
fi
if [ "${loader_available}" != yes ] || [ "${loader_status_trusted}" != yes ] ||
   [ "${loader_phase}" != active ] || [ "${loader_protection}" != yes ] ||
   [ "${loader_hooks_ok}" != yes ] || [ "${loader_policy_ok}" != yes ]; then
    loader_protection=no
elif [ "${loader_catalog_ok}" = yes ] && [ "$(status_field loader_enforcement_ready || true)" = yes ]; then
    phase3_enforcement_ready=yes
fi
if [ "${loader_full_permitted}" != yes ] || [ "${phase3_enforcement_ready}" != yes ] ||
   [ "${loader_mode}" != full ] || [ "${loader_effective_mode}" != full ] ||
   [ "${loader_known_gaps}" != none ]; then
    loader_full_permitted=no
    if [ "${loader_effective_mode}" = full ]; then
        loader_effective_mode=degraded
    fi
fi

job_cgroup_enforcement=unverified
if [ "$phase3_enforcement_ready" = yes ] && [ "$(status_field job_cgroup_enforcement || true)" = active ]; then
    job_cgroup_enforcement=active
fi
required_for_full="yes"
[ "${kernel_minimum_ok}" = "yes" ] || required_for_full="no"
[ "${cgroup_v2}" = "yes" ] || required_for_full="no"
[ "${job_cgroup_enforcement}" = "active" ] || required_for_full="no"
[ "${btf_vmlinux}" = "yes" ] || required_for_full="no"
[ "${bpf_lsm}" = "yes" ] || required_for_full="no"
[ "${zfs_xattr_sa}" = "yes" ] || required_for_full="no"
[ "${l400_root_persistent}" = "yes" ] || required_for_full="no"
[ "${phase3_enforcement_ready}" = "yes" ] || required_for_full="no"
[ "${loader_full_permitted}" = "yes" ] || required_for_full="no"

effective_mode="degraded"
case "${loader_mode}" in
    dev)
        effective_mode="dev"
        ;;
    full)
        if [ "${required_for_full}" = "yes" ]; then
            effective_mode="full"
        else
            effective_mode="degraded"
        fi
        ;;
    degraded)
        effective_mode="degraded"
        ;;
    *)
        if [ -n "${boot_mode}" ]; then
            effective_mode="degraded"
        else
            effective_mode="dev"
        fi
        ;;
esac

report="kernel_release=${kernel_release}
kernel_minimum_ok=${kernel_minimum_ok}
arch=${arch}
boot_mode=${boot_mode:-unknown}
ptf_confirmed_version=${ptf_version}
ptf_active_count=${ptf_count}
loader_mode=${loader_mode:-unknown}
loader_phase=${loader_phase:-unknown}
loader_protection_active=${loader_protection:-no}
loader_status_available=${loader_available:-no}
loader_status_trusted=${loader_status_trusted:-no}
loader_status_error=${loader_status_error:-helper-unavailable-or-incompatible}
loader_catalog_ok=${loader_catalog_ok:-no}
loader_full_permitted=${loader_full_permitted:-no}
expected_policy_version=${expected_policy_version:-unknown}
expected_hooks=${expected_hooks:-unknown}
loader_hooks=${loader_hooks:-unknown}
loader_policy_version=${loader_policy_version:-unknown}
loader_runtime_version=${loader_runtime_version:-unknown}
loader_ebpf_version=${loader_ebpf_version:-unknown}
loader_bpf_sha256=${loader_bpf_sha256:-unknown}
loader_effective_mode=${loader_effective_mode:-unknown}
loader_known_gaps=${loader_known_gaps:-unknown}
loader_hooks_ok=${loader_hooks_ok}
loader_policy_ok=${loader_policy_ok}
phase3_enforcement_ready=${phase3_enforcement_ready}
bpf_lsm=${bpf_lsm}
btf_vmlinux=${btf_vmlinux}
cgroup_v2=${cgroup_v2}
job_cgroup_enforcement=${job_cgroup_enforcement}
lam_tbi=${lam_tbi}
zfs_tools=${zfs_tools}
zfs_dataset=${zfs_dataset:-unknown}
zfs_xattr_sa=${zfs_xattr_sa}
l400_root=${l400_root}
l400_root_exists=${l400_root_exists}
l400_root_source=${l400_root_source}
l400_root_fstype=${l400_root_fstype}
l400_root_backend=${l400_root_backend}
l400_root_persistent=${l400_root_persistent}
required_for_full=${required_for_full}
effective_mode=${effective_mode}
loader_error=${loader_error:-none}
"

if [ "${write_output}" = "1" ]; then
    support_parent="$(dirname "${output_path}")"
    mkdir -p -m 0755 "${support_parent}"
    support_uid="$(id -u)"
    support_owner="$(stat -c %u "${support_parent}")"
    support_mode="$(stat -c %a "${support_parent}")"
    if [ -L "${support_parent}" ] || [ "$((0${support_mode} & 022))" -ne 0 ] ||
       { [ "${support_owner}" != "${support_uid}" ] && [ "${support_owner}" != 0 ]; }; then
        echo "ERROR: unsafe support profile directory" >&2
        exit 1
    fi
    if [ -e "${output_path}" ] || [ -L "${output_path}" ]; then
        if [ -L "${output_path}" ] || [ ! -f "${output_path}" ] ||
           [ "$(stat -c %h "${output_path}")" != 1 ] ||
           [ "$(stat -c %u "${output_path}")" != "${support_uid}" ]; then
            echo "ERROR: unsafe existing support profile" >&2
            exit 1
        fi
    fi
    support_tmp="$(mktemp "${support_parent}/.support-profile-XXXXXX")"
    trap 'rm -f "${support_tmp}"' EXIT
    trap 'exit 1' HUP INT TERM
    printf '%s' "${report}" > "${support_tmp}"
    chmod 0644 "${support_tmp}"
    mv -fT "${support_tmp}" "${output_path}"
    trap - EXIT HUP INT TERM
fi

printf '%s' "${report}"
