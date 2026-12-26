#!/usr/bin/env bash
# Opt-in PostgreSQL lifetime or standalone libpq tests. No network or host mounts.
set -euo pipefail
umask 077
if [[ $# != 1 || ( "$1" != --libpq && ( ! -x "$1" || ! -f "$1" ) ) ]]; then
    echo "Usage: $0 L400_LIBTEST_BINARY | --libpq" >&2
    exit 2
fi
# postgres:19.0-trixie, inspected 2026-12-25.
image=postgres@sha256:a3b48114862b375a73475637947e96ac529f8833eb805f85e9b3c7257e5f03e8
payload() {
    if [[ $1 == --libpq ]]; then
        python3 -B "$(dirname "$0")/private_libpq.py" "$image"
    else
        cat -- "$1"
    fi
}
mode=lifetime
if [[ $1 == --libpq ]]; then
    mode=libpq
else
    sha256sum -- "$1"
fi
echo "$image"
# Keep credentials, socket, cluster and test program inside this disposable container.
# Use the named account so Docker retains its supplementary NSS groups.
payload "$1" | docker run --rm --pull=never --network none --read-only --cap-drop ALL \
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
        if [[ $1 == libpq ]]; then
            tar -xof -
            sha256sum --check --strict inputs.sha256
            cat inputs.sha256
            chmod 700 libpq_probe postgres_live
            ./libpq_probe --nocapture --exact existing_libpq_library_loads_without_a_database_connection | tee probe
            grep -Fq "libpq client library version 190000;" probe
            grep -Fq "test result: ok. 1 passed; 0 failed;" probe
        else
            cat > libtest
            chmod 700 libtest
        fi
        mkdir socket
        od -An -N32 -tx1 /dev/urandom | tr -d " \n" > password
        printf "\n" >> password
        initdb -D data --username=l4_fixture_admin --no-locale --encoding=UTF8 \
            --auth-local=scram-sha-256 --auth-host=reject --pwfile=password > initdb.log
        printf "host=/fixture/socket user=l4_fixture_admin dbname=postgres password=%s\n" \
            "$(cat password)" > admin.conf
        pg_ctl -D data -l /fixture/pg.log -o "-c listen_addresses= -k /fixture/socket" -w start
        trap "pg_ctl -D data -m fast -w stop" EXIT
        if [[ $1 == libpq ]]; then
            export L400_SQL_AUTHORIZED_TEST_DSN="host=/fixture/socket user=l4_fixture_admin dbname=postgres"
            PGPASSWORD="$(cat password)" ./postgres_live --ignored --test-threads=1 --exact \
                live_parameter_null_no_data_and_server_sqlstate \
                live_explicit_cursor_and_transaction_sequence | tee results
            grep -Fq "test result: ok. 2 passed; 0 failed; 0 ignored;" results
        else
            export L400_PRIVATE_PG_FIXTURE=original-20261112
            ./libtest --ignored --test-threads=1 service::postgres_lifetime_tests:: | tee results
            passed=$(grep -c "^test service::postgres_lifetime_tests::.* \.\.\. ok$" results)
            (( passed >= 48 ))
            grep -Fq "test result: ok. $passed passed; 0 failed; 0 ignored;" results
        fi
        test "$(PGPASSWORD="$(cat password)" psql -h /fixture/socket -U l4_fixture_admin -d postgres -XqAt \
            -c "SELECT count(*) FROM pg_database WHERE NOT datistemplate AND datname <> current_database()")" = 0
    ' bash "$mode"
