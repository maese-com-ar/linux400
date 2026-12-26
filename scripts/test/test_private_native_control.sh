#!/usr/bin/env bash
# Each case owns one native test worker in a fresh, unprivileged PID namespace.
set -euo pipefail
umask 077
if [[ $# != 3 || "$EUID" == 0 || ! -f "$1" || ! -x "$1" ||
      ! "$2" =~ ^sha256:[0-9a-f]{64}$ || -e "$3" || -L "$3" ]]; then
    echo "Usage: $0 MUSL_L400_LIBTEST LOCAL_ALPINE_SDK_IMAGE_ID NEW_EVIDENCE_DIR" >&2
    exit 2
fi

repo=$(cd "$(dirname "$0")/../.." && pwd -P)
# The fixture compiles using its own Cargo manifest path. Recreate just that
# path in guest RAM, never bind-mount a workspace, account file or host socket.
[[ "$repo" == /*/* && "$repo" != *:* && "$repo" != *,* ]]
binary=$(realpath -e -- "$1")
program=$(basename -- "$binary")
[[ "$program" =~ ^[a-zA-Z0-9_-]+$ ]]
image=$2
test "$(docker image inspect --format '{{.Id}}' "$image")" = "$image"
source_dir="$repo/scripts/test/fixtures"
source_file="$source_dir/native_private_rpc.c"
test ! -L "$source_file"
release=$(sed -n 's/^ALPINE_RELEASE=.*:-\([0-9.]*\)}"$/\1/p' "$repo/scripts/build/build_alpine_base.sh")
[[ "$release" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
mkdir -- "$3"
output=$(realpath -e -- "$3")
sha256sum "$binary" "$source_file" >"$output/inputs.sha256"
printf '%s\n' "$image" >"$output/image.id"
target_hash=$(cut -d' ' -f1 "$output/inputs.sha256" | head -1)
source_hash=$(cut -d' ' -f1 "$output/inputs.sha256" | tail -1)

exercise_worker() {
    local case_name=$1
    local qualified="service::activation::binder::imports::resources::host::tests::shared_data::cl_only::direct::$case_name"
    local log="$output/$case_name.log"
    local ram=rw,exec,nosuid,nodev,mode=0700,uid=65534,gid=65534
    date --utc --iso-8601=ns >>"$output/timing"
    if ! tar --format=ustar -cf - -C "$(dirname "$binary")" "$program" -C "$source_dir" native_private_rpc.c |
        docker run --rm --network none --pull=never --read-only --cap-drop ALL \
            --security-opt no-new-privileges --user 65534:65534 --cpus 2 --memory 768m --pids-limit 128 \
            --tmpfs "/tmp:$ram,size=216m" --tmpfs "$repo:$ram,size=256m" \
            -i --entrypoint /bin/sh "$image" -ec '
                umask 077
                ulimit -c 0
                test "$(id -u)" = 65534
                test "$(cat /etc/alpine-release)" = "$6"
                /usr/bin/cc -dumpfullversion
                cd "$1"
                tar -xof -
                printf "%s  %s\n%s  native_private_rpc.c\n" "$3" "$2" "$4" | sha256sum -c -
                chmod 700 "$2"
                mkdir -p libl400 scripts/test/fixtures
                mv native_private_rpc.c scripts/test/fixtures/
                cd libl400
                timeout -k 5 45 "../$2" --ignored --test-threads=1 --nocapture --exact "$5"
            ' sh "$repo" "$program" "$target_hash" "$source_hash" "$qualified" "$release" >"$log" 2>&1 ||
        ! grep -Fq "test $qualified ... " "$log" ||
        ! grep -Fq 'test result: ok. 1 passed; 0 failed; 0 ignored;' "$log"; then
        printf 'FAIL %s, inspect %s\n' "$case_name" "$log" >&2
        return 1
    fi
    printf 'PASS %s\n' "$case_name"
}

# Never issue a control if the ordinary preflight cannot finish. Do not
# re-submit an ambiguous attempt. Preserve the transcripts of independent cases.
exercise_worker actual_engine_witness_preflight_without_control
failed=0
for scenario in \
    actual_hold_rejects_service_work_without_claiming_cooperative_pause \
    actual_endjob_engine_interruption_witness \
    actual_controlled_no_sql_cleanup_reaps_and_retains_namespace_without_ended_promotion \
    actual_zero_delay_escalation_preserves_uncertain_session_and_never_replays_cleanup
do
    exercise_worker "$scenario" || failed=1
done
date --utc --iso-8601=ns >>"$output/timing"
sha256sum --check --status "$output/inputs.sha256"
(cd "$output" && sha256sum inputs.sha256 image.id timing actual_*.log >SHA256SUMS)
exit "$failed"
