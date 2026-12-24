#!/usr/bin/env bash
# Run only the opt-in real PG tests from the l400 libtest binary. No host mounts.
set -euo pipefail
umask 077
if [[ $# != 1 || ! -x "$1" || ! -f "$1" ]]; then
    echo "Usage: $0 L400_LIBTEST_BINARY" >&2
    exit 2
fi
# postgres:19.0-trixie, inspected 2026-12-24.
image=postgres@sha256:a3b48114862b375a73475637947e96ac529f8833eb805f85e9b3c7257e5f03e8
sha256sum -- "$1"
# Keep credentials, socket, cluster and test program inside this disposable container.
# Use the named account so Docker retains its supplementary NSS groups.
docker run --rm --pull=never --network none --read-only --cap-drop ALL \
    --security-opt no-new-privileges --user postgres --cpus 2 --memory 1536m --pids-limit 128 \
    --tmpfs /fixture:rw,exec,nosuid,nodev,uid=999,gid=999,mode=0700,size=850m \
    --tmpfs /tmp:rw,exec,nosuid,nodev,mode=1777,size=240m \
    --tmpfs /var/lib/postgresql:rw,nosuid,nodev,uid=999,gid=999,mode=0700 \
    --entrypoint /bin/bash -i "$image" -ceu '
        umask 077
        set -o pipefail
        test "$(id -u)" = 999
        test "$(id -G | tr " " "\n" | sort -nu)" = "$(id -G postgres | tr " " "\n" | sort -nu)"
        cd /fixture
        cat > libtest
        chmod 700 libtest
        mkdir socket
        od -An -N32 -tx1 /dev/urandom | tr -d " \n" > password
        printf "\n" >> password
        initdb -D data --username=l4_fixture_admin --no-locale --encoding=UTF8 \
            --auth-local=scram-sha-256 --auth-host=reject --pwfile=password > initdb.log
        printf "host=/fixture/socket user=l4_fixture_admin dbname=postgres password=%s\n" \
            "$(cat password)" > admin.conf
        pg_ctl -D data -l /fixture/pg.log -o "-c listen_addresses= -k /fixture/socket" -w start
        trap "pg_ctl -D data -m fast -w stop" EXIT
        export L400_PRIVATE_PG_FIXTURE=original-20261112
        ./libtest --ignored --test-threads=1 service::postgres_lifetime_tests:: | tee results
        grep -Eq "test result: ok. [1-9][0-9]* passed; 0 failed" results
        test "$(PGPASSWORD="$(cat password)" psql -h /fixture/socket -U l4_fixture_admin -d postgres -XqAt \
            -c "SELECT count(*) FROM pg_database WHERE NOT datistemplate AND datname <> current_database()")" = 0
    ' < "$1"
