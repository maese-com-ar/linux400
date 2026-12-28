#!/usr/bin/env bash
# Start one official runner in a new systemd sandbox. The coordinator has
# already checked the job, commit and immutable source and artifact hashes.
set -euo pipefail
umask 077
id=$1
root=$2
[[ $id =~ ^[0-9]+-[0-9]+$ && $root =~ ^/var/lib/waimanu-channel-staging/jobs/waimanu-channel\.[[:alnum:]]{10}$ ]]
runtime=/opt/waimanu-channel
test "$(id -u)" = 0
test "$(uname -m)" = aarch64
test "$(stat -c '%u:%a' "$root")" = 0:700
test "$(stat -c '%u:%a' "$runtime")" = 0:755
(cd "$runtime"; sha256sum --quiet -c SHA256SUMS)
cd "$root"
test -d job/source && test -f job/revision
test -z "$(find job ! -type d ! -type f -print -quit)"
chown -R root:root job
chmod -R a=rX job
unit="waimanu-channel-$id"
home="/var/lib/$unit"
test ! -e "$home"
trap 'test ! -f jit || unlink jit' EXIT
cat > jit
test -s jit
# A fresh DynamicUser gets one JIT configuration. No Docker socket, shared
# worktrees, signing keys, host home, metadata endpoints or deployment access.
systemd-run --quiet --wait --collect --unit="$unit" --slice=oracleci.slice \
  -p DynamicUser=yes -p "StateDirectory=$unit" -p StateDirectoryMode=0700 \
  -p "WorkingDirectory=$home" -p UMask=0077 -p "LoadCredential=jit:$root/jit" \
  -p "BindReadOnlyPaths=$runtime/runner/bin:$home/bin" \
  -p "BindReadOnlyPaths=$runtime/runner/externals:$home/externals" \
  -p "BindReadOnlyPaths=$root/job:/opt/waimanu-job" \
  -p "BindReadOnlyPaths=$runtime/policy.json:/etc/containers/policy.json" \
  -p 'InaccessiblePaths=-/run/docker.sock -/run/containerd -/run/k3s -/srv -/var/lib/oracle-ci' \
  -p MemoryMax=4G -p CPUQuota=200% -p TasksMax=256 -p RuntimeMaxSec=7800 \
  -p NoNewPrivileges=yes -p ProtectSystem=strict -p ProtectHome=yes \
  -p ProtectKernelTunables=yes -p PrivateDevices=yes -p PrivateTmp=yes -p RestrictSUIDSGID=yes \
  -p ProtectControlGroups=yes -p ProtectKernelModules=yes -p ProtectProc=invisible \
  -p 'CapabilityBoundingSet=' -p 'RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6' \
  -p 'IPAddressDeny=169.254.0.0/16 fe80::/10 127.0.0.0/8 ::1/128 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 fc00::/7' \
  -p 'IPAddressAllow=127.0.0.53/32' \
  --setenv="HOME=$home" --setenv="PATH=$runtime:/usr/bin:/bin" \
  /bin/bash -euc '
    test -x ./bin/Runner.Listener
    export ACTIONS_RUNNER_INPUT_JITCONFIG="$(cat "$CREDENTIALS_DIRECTORY/jit")"
    exec ./bin/Runner.Listener run
  '
test -f "$home/result.json"
test ! -L "$home/result.json"
test "$(stat -c %s "$home/result.json")" -lt 65536
cat "$home/result.json"
