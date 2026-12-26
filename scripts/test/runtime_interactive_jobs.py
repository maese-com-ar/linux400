"""Public service checks for connected jobs. No inspection via process IDs."""
from contextlib import closing
import json
import time
from test_runtime_database import Session

KIND = "TYPE(*INTERACT)"


def log_prompt_matches(parameters):
    return [(p["PARAMETER"], p["DEFAULT"], p["REQUIRED"]) for p in parameters] == [
        ("JOB", "*", "false"), ("FROM", "1", "false"), ("MAXENT", "1024", "false"),
        ("TYPE", "", "false"), ("SESSION", "", "false"),
    ]


def rows(response):
    table = response["tables"][0]
    return [dict(zip(table["columns"], row, strict=True)) for row in table["rows"]]


def reference(job):
    selector = f"{job['NUMBER']}/{job['USER']}/{job['NAME']}"
    return f"JOB({selector})", KIND, f"SESSION('{job['SESSION_ID']}')"


def revoked(admin, first, second, foreign, check):
    jobs = rows(first.call("WRKACTJOB", KIND))
    check("interactive jobs are limited to the live UID and profile",
          len(jobs) == 2 and {row["SESSION_ID"] for row in jobs} ==
          {first.info["job_id"], second.info["job_id"]} and
          all(row["USER"] == first.info["profile"] for row in jobs))
    other, = rows(foreign.call("WRKJOB", "JOB(*)"))
    denied = first.call("WRKJOB", *reference(other), succeeds=False)
    hidden = first.call("DSPJOBLOG", *reference(other), succeeds=False)
    check("knowing another identity's number and session cannot reveal a job or its history",
          not denied.get("tables") and not hidden.get("tables") and
          not rows(first.call("WRKACTJOB", KIND, f"USER({other['USER']})")))
    sibling, = [row for row in jobs if row["CURRENT"] == "*NO"]
    for definition, verb, arguments in (
        ("WRKACTJOB", "WRKACTJOB", (KIND,)),
        ("WRKJOB", "WRKJOB", reference(sibling)),
        ("DSPJOBLOG", "DSPJOBLOG", reference(sibling)),
        ("L400DSPSESSIONLOG", "DSPJOBLOG", reference(sibling)),
    ):
        grant = [f"OBJ(QSYS/{definition})", "OBJTYPE(*CMD)", f"USER({first.info['profile']})"]
        admin.call("GRTOBJAUT", *grant, "AUT(*EXCLUDE)")
        denied = first.call(verb, *arguments, succeeds=False)
        admin.call("RVKOBJAUT", *grant, "AUT(*ALL)")
        check(f"live {verb} rechecks {definition} authority on every request",
              not denied.get("tables") and bool(rows(first.call(verb, *arguments))))


def exercise(runtime, check):
    call = runtime.call
    mine = runtime.session.info["job_id"]
    own, = rows(call("WRKJOB", *runtime.prompted("WRKJOB")))
    check("WRKJOB defaults to the live caller, not a PID",
          own["SESSION_ID"] == mine and own["CURRENT"] == "*YES" and own["COMMAND"] == "WRKJOB")
    args = runtime.prompted("WRKACTJOB", TYPE="*INTERACT", USER="*CURRENT", SEQ="*STATUS")
    with closing(Session(runtime.endpoint)) as other:
        other.call("DSPLIB", "LIB(SECRETTEST)", succeeds=False)
        active, waiting = rows(call("WRKACTJOB", *args))
        check("live jobs distinguish the current request and the waiting peer without arguments",
              active["STATUS"] == "ACTIVE" and active["SESSION_ID"] == mine and
              active["COMMAND"] == "WRKACTJOB" and waiting["STATUS"] == "WAIT" and
              waiting["COMMAND"] is None and waiting["CURRENT"] == "*NO" and
              waiting["SESSION_ID"] == other.info["job_id"] and waiting["NUMBER"] != active["NUMBER"])
        selected = reference(waiting)
        detail, = rows(call("WRKJOB", *selected))
        check("qualified interactive drilldown pins the original connection",
              detail["SESSION_ID"] == waiting["SESSION_ID"] and len(detail["NUMBER"]) == 6 and
              detail["NAME"].startswith("QPADEV") and
              rows(call("WRKACTJOB", KIND, selected[0]))[0]["SESSION_ID"] == detail["SESSION_ID"])
        log = call("DSPJOBLOG", *selected, "FROM(3)", "MAXENT(2)")
        check("interactive log has command observations, a finite endpoint and no payload",
              [r["CLASS"] for r in rows(log)] == ["*INTENT", "*ERROR"] and
              "SECRETTEST" not in json.dumps(log) and
              log["tables"][1]["rows"] == [[waiting["SESSION_ID"], "4"]])
        for verb, values in (
            ("WRKJOB", [*selected[:2], f"SESSION('{mine}')"]),
            ("WRKJOB", [selected[0], selected[2]]),
            ("WRKJOB", ["JOB(*)", "TYPE(*BATCH)"]),
            ("WRKJOB", [selected[0].replace(waiting["NAME"], "OTHER"), KIND]),
            ("WRKACTJOB", [KIND, "OBJID(IGNORED)"]),
            ("WRKACTJOB", [KIND, "SBS(QBATCHSBS)"]),
            ("WRKACTJOB", [KIND, "SEQ(*CPU)"]),
            ("WRKACTJOB", [KIND, "SEQ(*STG)"]),
            ("WRKACTJOB", [KIND, "TYPE(*BATCH)"]),
            ("DSPJOBLOG", [*selected, "MAXENT(0)"]),
            ("DSPJOBLOG", [*selected, "FROM(0)"]),
            ("DSPJOBLOG", [*selected, "MAXENT(1025)"]),
            ("ENDJOB", selected), ("HLDJOB", selected), ("RLSJOB", selected),
        ):
            check(f"invalid {verb} combination rejected before delivery or control ({values[-1].split('(')[0]})",
                  not call(verb, *values, success=False).get("tables"))
        check("invalid controls leave both interactive jobs connected", len(rows(call("WRKACTJOB", KIND))) == 2)
        other.call("SIGNOFF")
        check("a signed-off connection disappears immediately", len(rows(call("WRKACTJOB", KIND))) == 1 and
              not call("WRKJOB", *selected, success=False).get("tables"))
    with closing(Session(runtime.endpoint)) as lost:
        old = lost.info["job_id"]
        check("a newly admitted peer appears", len(rows(call("WRKACTJOB", KIND))) == 2)
    deadline = time.monotonic() + 3
    while len(rows(call("WRKACTJOB", KIND))) != 1 and time.monotonic() < deadline:
        time.sleep(.025)
    check("a disconnect leaves queryable history but no live job",
          len(rows(call("WRKACTJOB", KIND))) == 1 and
          bool(rows(call("L400DSPSESSIONLOG", f"SESSION('{old}')"))))
    return selected
