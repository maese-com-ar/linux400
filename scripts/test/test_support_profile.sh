#!/bin/bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
if [[ "${L400_TEST_PREBUILT:-0}" != 1 ]]; then
    (cd "${ROOT_DIR}" && cargo build --locked -p l400-loader)
fi
target_dir="${CARGO_TARGET_DIR:-${ROOT_DIR}/target}"
[[ "$target_dir" == /* ]] || target_dir="${ROOT_DIR}/$target_dir"
L400_TEST_BIN_DIR="${L400_TEST_BIN_DIR:-$target_dir/debug}"
[[ -x "${L400_TEST_BIN_DIR}/l400-loader" ]] || { echo 'Missing l400-loader binary' >&2; exit 1; }
export PATH="${L400_TEST_BIN_DIR}:${PATH}"
umask 077
TMP_RUN="$(mktemp -d)"
trap 'rm -rf "$TMP_RUN"' EXIT
export L400_ROOT="${TMP_RUN}/catalog"
mkdir "$L400_ROOT"

assert_non_empty_field() {
    local output="$1"
    local key="$2"
    grep -Eq "^${key}=.+" <<<"${output}" &&
        ! grep -Eq "^${key}=unknown$" <<<"${output}"
}

DEV_RUN="${TMP_RUN}/dev"
mkdir -p "${DEV_RUN}"
cat > "${DEV_RUN}/loader-status" <<'EOF'
mode=dev
protection_active=0
phase=fallback
attached_hooks=
policy_version=
runtime_version=0.2.0
ebpf_version=0.2.0
effective_mode=dev
known_gaps=kernel-enforcement-inactive,runtime-only-authority
last_error=test-dev
EOF
printf 'live\n' > "${DEV_RUN}/boot-mode"

DEV_OUTPUT="$(L400_RUN_DIR="${DEV_RUN}" sh "${ROOT_DIR}/scripts/runtime/l400-support-report.sh" --write)"
printf '%s\n' "${DEV_OUTPUT}"
grep -q '^loader_mode=dev$' <<<"${DEV_OUTPUT}"
grep -q '^expected_policy_version=v2\.9$' <<<"${DEV_OUTPUT}"
grep -q '^loader_status_available=yes$' <<<"${DEV_OUTPUT}"
export FIXTURE_HOOKS="$(sed -n 's/^expected_hooks=//p' <<<"$DEV_OUTPUT")"
[[ "$(awk -F, '{print NF}' <<<"$FIXTURE_HOOKS")" = 25 ]]
grep -q '^effective_mode=dev$' <<<"${DEV_OUTPUT}"
grep -q '^phase3_enforcement_ready=no$' <<<"${DEV_OUTPUT}"
assert_non_empty_field "${DEV_OUTPUT}" "loader_runtime_version"
grep -q '^loader_effective_mode=dev$' <<<"${DEV_OUTPUT}"
grep -q '^loader_known_gaps=kernel-enforcement-inactive,runtime-only-authority$' <<<"${DEV_OUTPUT}"
grep -q '^required_for_full=' <<<"${DEV_OUTPUT}"
grep -q '^l400_root_backend=' <<<"${DEV_OUTPUT}"
grep -q '^l400_root_persistent=' <<<"${DEV_OUTPUT}"
grep -q '^effective_mode=dev$' "${DEV_RUN}/support-profile"

DEGRADED_RUN="${TMP_RUN}/degraded"
mkdir -p "${DEGRADED_RUN}"
cat > "${DEGRADED_RUN}/loader-status" <<'EOF'
mode=degraded
protection_active=0
phase=fallback
attached_hooks=
policy_version=
runtime_version=0.2.0
ebpf_version=0.2.0
effective_mode=degraded
known_gaps=kernel-enforcement-inactive,runtime-only-authority
last_error=test-degraded
EOF
printf 'installed\n' > "${DEGRADED_RUN}/boot-mode"

DEGRADED_OUTPUT="$(L400_RUN_DIR="${DEGRADED_RUN}" sh "${ROOT_DIR}/scripts/runtime/l400-support-report.sh" --write)"
printf '%s\n' "${DEGRADED_OUTPUT}"
grep -q '^loader_mode=degraded$' <<<"${DEGRADED_OUTPUT}"
grep -q '^effective_mode=degraded$' <<<"${DEGRADED_OUTPUT}"
grep -q '^phase3_enforcement_ready=no$' <<<"${DEGRADED_OUTPUT}"
grep -q '^loader_effective_mode=degraded$' <<<"${DEGRADED_OUTPUT}"
grep -q '^cgroup_v2=' <<<"${DEGRADED_OUTPUT}"
grep -q '^btf_vmlinux=' <<<"${DEGRADED_OUTPUT}"
grep -q '^l400_root=' <<<"${DEGRADED_OUTPUT}"
grep -q '^effective_mode=degraded$' "${DEGRADED_RUN}/support-profile"

PHASE3_RUN="${TMP_RUN}/phase3"
mkdir -p "${PHASE3_RUN}"
cat > "${PHASE3_RUN}/loader-status" <<'EOF'
mode=full
protection_active=1
phase=active
attached_hooks=file_open,bprm_creds_from_file,bprm_check_security
policy_version=phase3-v1
runtime_version=0.2.0
ebpf_version=0.2.0
effective_mode=full
known_gaps=none
last_error=none
EOF

PHASE3_OUTPUT="$(L400_RUN_DIR="${PHASE3_RUN}" sh "${ROOT_DIR}/scripts/runtime/l400-support-report.sh" --write)"
printf '%s\n' "${PHASE3_OUTPUT}"
grep -q '^loader_mode=full$' <<<"${PHASE3_OUTPUT}"
grep -q '^loader_hooks_ok=no$' <<<"${PHASE3_OUTPUT}"
grep -q '^loader_policy_ok=no$' <<<"${PHASE3_OUTPUT}"
assert_non_empty_field "${PHASE3_OUTPUT}" "loader_ebpf_version"
grep -q '^loader_known_gaps=loader-unavailable,kernel-enforcement-unconfirmed$' <<<"${PHASE3_OUTPUT}"
grep -q '^phase3_enforcement_ready=no$' <<<"${PHASE3_OUTPUT}"
grep -q '^phase3_enforcement_ready=no$' "${PHASE3_RUN}/support-profile"
grep -q '^loader_phase=lost$' <<<"${PHASE3_OUTPUT}"
grep -q '^loader_full_permitted=no$' <<<"${PHASE3_OUTPUT}"
grep -q '^required_for_full=no$' <<<"${PHASE3_OUTPUT}"

# Contradictory synthetic helper replies exercise the shell boundary only.
# Never modify loader-status, invoke a kernel attachment or grant privileges.
mkdir "$TMP_RUN/tools"
cat > "$TMP_RUN/tools/l400-loader" <<'EOF'
#!/bin/sh
cat <<REPORT
support_status_format=1
loader_status_available=yes
loader_status_trusted=${TRUSTED:-yes}
loader_mode=full
loader_phase=${PHASE:-active}
loader_protection_active=yes
loader_catalog_ok=${CATALOG:-yes}
loader_policy_version=${POLICY:-v2.9}
expected_policy_version=${EXPECTED:-v2.9}
loader_hooks=${HOOKS:-$FIXTURE_HOOKS}
expected_hooks=$FIXTURE_HOOKS
loader_policy_ok=yes
loader_hooks_ok=yes
loader_effective_mode=full
loader_known_gaps=none
loader_full_permitted=yes
loader_enforcement_ready=yes
job_cgroup_enforcement=${WORKERS:-unverified}
REPORT
exit "${HELPER_EXIT:-0}"
EOF
cat > "$TMP_RUN/tools/uname" <<'EOF'
#!/bin/sh
case "$1" in -r) echo "${RELEASE:-6.11.0-test}" ;; -m) echo x86_64 ;; esac
EOF
chmod 700 "$TMP_RUN/tools/"*
export PATH="$TMP_RUN/tools:$PATH" L400_RUN_DIR="$DEGRADED_RUN"
report="${ROOT_DIR}/scripts/runtime/l400-support-report.sh"
for invalid in HELPER_EXIT=23 TRUSTED=no PHASE=lost CATALOG=no POLICY=v2.5 HOOKS=file_open; do
    output="$(env "$invalid" sh "$report")"
    grep -q '^phase3_enforcement_ready=no$' <<<"$output"
    grep -q '^loader_full_permitted=no$' <<<"$output"
    grep -q '^effective_mode=degraded$' <<<"$output"
done
output="$(EXPECTED=v2.5 POLICY=v2.5 sh "$report")"
grep -q '^loader_policy_ok=no$' <<<"$output"
grep -q '^loader_protection_active=no$' <<<"$output"
for release in 6.9.9 6.10.22-test unknown 6.11.0-test 7.0.1; do
    output="$(RELEASE="$release" sh "$report")"
    case "$release" in 6.11*|7.*) expected=yes ;; *) expected=no ;; esac
    grep -q "^kernel_minimum_ok=$expected$" <<<"$output"
    grep -q '^job_cgroup_enforcement=unverified$' <<<"$output"
    grep -q '^required_for_full=no$' <<<"$output"
    grep -q '^effective_mode=degraded$' <<<"$output"
done
WORKERS=active sh "$report" | grep '^job_cgroup_enforcement=active$' >/dev/null
TRUSTED=no WORKERS=active sh "$report" | grep '^job_cgroup_enforcement=unverified$' >/dev/null
