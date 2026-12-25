"""PostgreSQL official-entrypoint readiness, before authenticated assertions."""


def command():
    # During initdb the PID1 entrypoint shell starts a temporary postmaster;
    # pg_isready alone accepts that window before POSTGRES_DB is created.
    return ['sh', '-c', 'test "$(cat /proc/1/comm)" = postgres && '
            'exec pg_isready -h /probe -U postgres -d linux400']
