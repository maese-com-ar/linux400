#!/usr/bin/env bash
# Synthetic workloads on isolated services. Never use a configured database.
set -euo pipefail
umask 077
if (( EUID == 0 || $# != 4 )); then
    echo "Usage (unprivileged): $0 BIN_DIR PG_BIN_DIR COBOL_ROOT NEW_EVIDENCE_DIR" >&2
    exit 2
fi
bins=$(realpath -e -- "$1")
pg=$(realpath -e -- "$2")
cob=$(realpath -e -- "$3")
mkdir -m 0700 -- "$4"
out=$(realpath -e -- "$4")
cd "$(dirname "$0")/../.."
unset L400_RUNTIME_FD L400_RUNTIME_SOCKET L400_ROOT L400_RUN_DIR L400_SPOOL_DIR
export PYTHONDONTWRITEBYTECODE=1
tools=(l400-bootstrap l400-runtime l400cmd l400-ptf-create l400-pg-backup
       l400-order-entry-demo l400-order-close-demo c400c clc cob400c)
for executable in "${tools[@]/#/$bins/}" "$pg"/{postgres,initdb,psql} "$cob/usr/bin/cobc"; do
    [[ -x "$executable" ]] || { echo "Missing executable: $executable" >&2; exit 2; }
done
# Verify inputs again at completion, including the SDK used by C/CL/COBOL.
sha256sum -- "${tools[@]/#/$bins/}" "$bins/libl400.a" "$pg"/{postgres,initdb,psql} \
    "$cob/usr/bin/cobc" > "$out/inputs.sha256"
run_check() {
    local check="$1" log="${log_name:-$1}"
    shift
    echo "=== $log ==="
    python3 -B "scripts/test/test_$check.py" "$@" 2>&1 | tee "$out/$log.log"
}
run_check ptf_signature --validator "$bins/l400-ptf-create"
run_check ptf_service --validator "$bins/l400-ptf-create"
run_check ptf_github --validator "$bins/l400-ptf-create"
run_check savsys_transfer
for check in source_command_policy named_user_jobs batch_history_pages batch_quota_isolation rcvjob_positive_local; do
    run_check "$check" --bin-dir "$bins" --evidence "$out/$check.json"
done
run_check profile_resource_budget --bin-dir "$bins" --active-catalog-contention \
    --evidence "$out/profile_resource_budget.json"
run_check postgresql_backup_local --bin-dir "$bins" --postgres-bin-dir "$pg" \
    --evidence "$out/postgresql_backup_local.json"
run_check order_close_application --bin-dir "$bins" --cobol-toolchain-root "$cob" \
    --source-dir "$PWD/examples/order_close" --evidence "$out/order_close_application.json"
for scenario in search lifecycle; do
    log_name="order-$scenario" run_check order_search_local --bin-dir "$bins" \
        --postgres-bin-dir "$pg" --scenario "$scenario" --evidence-dir "$out/order-$scenario"
done
sha256sum --check --strict "$out/inputs.sha256"
echo "PASS local integration (single UID, no installed/full qualification)"
