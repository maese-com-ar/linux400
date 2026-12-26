"""A11. Observe system values, a confirmed edit, denial, persistence and recovery."""
from contextlib import closing

from installed_order_display import console
from order_report_probe import records

F12 = b"\x1b[24~"


def view(job):
    values = records(job, "WRKSYSVAL")
    revision, = {row["REVISION"] for row in values}
    return int(revision), {row["SYSVAL"]: row for row in values}


def change(job, field, text, rev, expected=True):
    return job.call("CHGSYSVAL", f"SYSVAL({field})", f"VALUE({text})", f"REVISION({rev})", succeeds=expected)


def exercise_values(runtime, terminal, credentials, check):
    with runtime(), closing(terminal()) as admin, closing(terminal("operone")) as operator:
        def services(job):
            return {row['ITEM']: row['VALUE'] for row in records(job, 'L400OPS')}
        overview = services(operator)
        check('installed supervisor identifies the live child and the database',
              overview['RUNTIME'] == overview['POSTGRESQL'] == 'ACTIVE' and overview['SSH'] == 'STOPPED'
              and 'REVISION' not in overview and 'PWRDWNSYS' not in overview
              and services(admin)['REVISION'].isdigit() and services(admin)['PWRDWNSYS'] == '*YES')
        diagnostics = {r['ITEM']: r['VALUE'] for r in records(admin, 'L400OPS', 'OP(SUPPORT)')}
        check('support uses the live IPL and omits operator profile and network fields',
              {'BASE', 'CONFIRMED_PTF', 'KERNEL', 'RUNTIME_BUILD', 'POLICY_BUILD', 'CATALOG_AVAILABLE',
               'DATABASE_AVAILABLE'} <= set(diagnostics)
              and not set(diagnostics) & {'ADDRESS', 'INTERFACES', 'DNS', 'GATEWAY', 'PROFILE', 'SYSTEM_NAME'})
        before_actions = records(admin, 'L400OPS', 'OP(EVENTS)')
        for request, authority in [('OP(EVENTS)', '*AUDIT'), ('OP(SUPPORT)', '*SERVICE'),
                                   ('OP(ENDSSH) CONFIRM(*YES)', 'Only interactive QSECOFR')]:
            reply = operator.call('L400OPS', *request.split(), succeeds=False)
            if (reply['code'] != 'CPF0001' or authority not in reply['message']
                    or 'L400OPS *ALL' not in reply['message'] or reply.get('tables')):
                raise AssertionError(f'Invalid authorization response for {request}')
        admin.call('STRCMTCTL')
        services(admin)
        change_denied = admin.call('L400OPS', 'OP(ENDSSH)', 'CONFIRM(*YES)', succeeds=False)
        admin.call('ROLLBACK')
        if records(admin, 'L400OPS', 'OP(EVENTS)') != before_actions:
            raise AssertionError('A denied operation reached the supervisor')
        admin.call('L400OPS', 'OP(STARTSSH)', 'CONFIRM(*YES)', succeeds=False)
        recent = records(admin, 'L400OPS', 'OP(EVENTS)')
        check('network disabled by default, authority and idle SQL required, failed actions retained',
              'idle SQL job' in change_denied['message'] and recent[0]['VALUE'] == 'STARTSSH FAILED'
              and services(admin)['SSH'] == 'STOPPED')
        first, before = view(admin)
        denied = view(operator)[1]
        check("WRKSYSVAL grants changes only to the interactive owner",
              before["QSYSNAME"]["CHANGE"] == "*YES" and all(row["CHANGE"] == "*NO" for row in denied.values()))
        change(operator, "QSYSNAME", "BADNAME", first, False)
        change(admin, "QSTGLOWLMT", "99", first, False)
        change(admin, "QKRNGRD", "YES", first, False)
        with closing(terminal()) as concurrent:
            if view(concurrent)[0] != first:
                raise AssertionError("Denied request changed system values")
            change(concurrent, "QSYSNAME", "SYSOPER", first)
        stale = change(admin, "QSYSNAME", "STALE", first, False)
        check("one administrator changes values, stale competing update denied",
              "Refresh WRKSYSVAL" in stale["message"] and view(operator)[1]["QSYSNAME"]["VALUE"] == "SYSOPER")
        admin.call("STRSQL", "SELECT 1")
        admin.call("STRCMTCTL")
        change(admin, "QTIMZON", "-0300", first+1, False)
        admin.call("ROLLBACK")
        change(admin, "QTIMZON", "-0300", first+1)
        status = {r["SETTING"]: r["VALUE"] for r in records(admin, "WRKSYSSTS")}
        check("operator time and both available volumes are observed through the SQL job",
              status["OPERATOR_TIME"].endswith("-0300") and status["SYSTEM_NAME"] == "SYSOPER"
              and all("MiB" in status[key] for key in ("CATALOG_AVAILABLE", "DATABASE_AVAILABLE")))
    with runtime(), closing(terminal()) as admin:
        rev, current = view(admin)
        check("system values and revision survive the service restart",
              rev == first+2 and current["QTIMZON"]["VALUE"] == "-0300"
              and current["QSYSNAME"]["VALUE"] == "SYSOPER")
        with console("opertwo", 132, 27, credentials) as screen:
            screen.see("standard operator", lambda text: "OPERTWO/" in text)
            screen.send(b"WRKSYSVAL\r")
            screen.see("read-only values", lambda text: "SYSOPER" in text and "QSYSNAME" in text)
            screen.send(b"2\r")
            screen.see("read-only profile", lambda text: "QSYSNAME is display-only" in text)
            screen.send(F12)
            screen.see("menu", lambda text: "Waimanu Linux Main Menu" in text)
            screen.send(b"SIGNOFF\r")
            if screen.proc.wait(timeout=15):
                raise AssertionError("Second operator terminal signoff")
        for i, field in enumerate(("QSYSNAME", "QTIMZON")):
            change(admin, field, before[field]["VALUE"], rev+i)
        check("132x27 display-only session denied and prior operator settings restored",
              view(admin)[0] == rev+2 and view(admin)[1]["QSYSNAME"]["VALUE"] == before["QSYSNAME"]["VALUE"])
