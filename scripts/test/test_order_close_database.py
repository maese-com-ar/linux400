#!/usr/bin/env python3
"""Explicit configured-service D11B/D11C integration, to run after native builds.

Requires a fresh ORDDEMO installed with --install --database in a dedicated test
runtime. Never creates/reconfigures PostgreSQL, starts/stops a service, retries a
failed request or cleans up partial objects. --verify-restart is read-only.
"""
import argparse
import json
import re
import time
from pathlib import Path
from test_order_close_application import expected
from test_runtime_database import Session
from order_close_observations import CONTRACT, blocked_workers, concurrent_effects, concurrent_overlap, concurrent_terminals, require_new_runtime, runtime_peer


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime-socket", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--verify-restart", type=Path,
                        help="Compare a previous PASS snapshot after an externally managed restart; no mutations")
    parser.add_argument("--concurrency", action="store_true",
                        help="Prepare B06 and require two overlapping native batch jobs; existing queue must permit two slots")
    parser.add_argument("--concurrency-jobq", help="Existing unqualified test queue with two active slots; never reconfigured by this probe")
    args = parser.parse_args()
    if args.concurrency_jobq is not None and (not args.concurrency or re.fullmatch(r"[A-Z][A-Z0-9_]{0,9}", args.concurrency_jobq) is None):
        parser.error("--concurrency-jobq requires --concurrency and an explicit canonical queue name")
    if args.concurrency and args.verify_restart:
        parser.error("Restart comparison is read-only; --concurrency is a separate mutating integration phase")
    args.evidence.parent.mkdir(parents=True, exist_ok=True)
    # Reserve evidence before touching the runtime; never overwrite old results.
    with args.evidence.open("x") as stream:
        report = {"result": "FAIL", "contract": CONTRACT, "checks": [], "commands": [],
                  "scope": "Configured PostgreSQL/native order-close integration only. Synthetic PF/SQL inputs. No private database fallback, global backup/replay, powerloss, multiUID, ARM64/full or installed ISO acceptance."}
        session = None

        def check(label, condition):
            report["checks"].append({"label": label, "status": "PASS" if condition else "FAIL"})
            print(("PASS " if condition else "FAIL ") + label, flush=True)
            if not condition:
                raise AssertionError(label)

        def call(command, *arguments, success=True):
            response = session.call(command, *arguments, succeeds=success, structured=True)
            report["commands"].append({"command": command, "arguments": arguments, "response": response})
            return response

        def rows(statement):
            return call("STRSQL", statement)["tables"][0]["rows"]

        def snapshot():
            return {
                "orders": rows("SELECT batch,ordid,sku,quantity,price FROM orddemo.orders ORDER BY batch,ordid"),
                "stock": rows("SELECT sku,quantity FROM orddemo.ordstock ORDER BY sku"),
                "ledger": rows("SELECT batch,payload,receipt,queueid FROM orddemo.ordclose ORDER BY batch"),
                "spool": call("WRKSPLF", "OUTQ(ORDDEMO/ORDOUT)")["tables"][0]["rows"],
                "control": call("RTVDTAARA", "DTAARA(ORDDEMO/LASTRUN)")["message"],
                "object_ids": {
                    name: call("DSPOBJD", f"OBJ(ORDDEMO/{name})")["tables"][0]["rows"][0][11]
                    for name in ["ORDERS", "ORDSTOCK", "ORDCLOSE", "ORDSVC", "CLOSE", "ORDRUN", "ORDOUT", "LASTRUN"]
                },
            }

        def close(batch, success=True):
            return call("CALL", "PGM(ORDDEMO/ORDRUN)", f"PARM({batch} DB)", success=success)

        try:
            session = Session(args.runtime_socket)
            report["runtime_peer"] = runtime_peer(session.socket)
            if args.verify_restart:
                previous = json.loads(args.verify_restart.read_text())
                if previous.get("result") != "PASS" or previous.get("contract") != CONTRACT or "snapshot" not in previous:
                    raise ValueError("Restart comparison requires successful evidence of the same PF input contract")
                require_new_runtime(previous.get("runtime_peer"), report["runtime_peer"])
                report["process_change_observed"] = True
                report["snapshot"] = snapshot()
                check("a different runtime peer reopens identical stock ledger spool producers and control without replay",
                      report["snapshot"] == previous["snapshot"])
                prior_race = previous.get("concurrency")
                if prior_race is not None:
                    if prior_race.get("result") != "PASS":
                        raise ValueError("Restart cannot adopt an incomplete concurrency run")
                    if prior_race.get("proof") != "native-gate-pg-lock-v1" or not blocked_workers(prior_race.get("blocked_backends", []), prior_race.get("backend_pids", []), prior_race.get("blocker_pid")):
                        raise ValueError("Restart cannot adopt concurrency evidence without both real blocked backends")
                    old_jobs = prior_race["terminal"]
                    concurrent_terminals(old_jobs, prior_race["job_logs"])
                    fields = ["NUMBER", "UID", "STATE", "RESULT", "SESSION_ID", "COMMAND", "DATABASE_CONTEXT", "JOBQ"]
                    reopened = []
                    for old in old_jobs:
                        table = call("WRKJOB", f"JOB({old['NUMBER']})")["tables"][0]
                        if len(table["rows"]) != 1:
                            raise ValueError("Durable concurrent job is absent or ambiguous after reopen")
                        current = dict(zip(table["columns"], table["rows"][0]))
                        reopened.append({field: current[field] for field in fields})
                    report["reopened_concurrent_jobs"] = reopened
                    check("reopened concurrent jobs retain terminal results and producer/session context",
                          reopened == [{field: old[field] for field in fields} for old in old_jobs])
            else:
                initial = snapshot()
                check("unused dedicated synthetic application is required before mutation",
                      initial["stock"] == [["NUT", "100"], ["TAPE", "100"], ["WIDGET", "100"]]
                      and initial["ledger"] == [] and initial["spool"] == []
                      and initial["control"] == "NONE".ljust(64))
                check("persistent input seed is explicit and exact",
                      initial["orders"] == [["B01", "1001", "WIDGET", "3", "19.99"],
                                            ["B01", "1002", "TAPE", "7", "0.10"],
                                            ["B01", "1003", "NUT", "2", "1.25"]])
                close("B01")
                first = snapshot()
                check("real native close commits all stock changes and one immutable report intent",
                      first["stock"] == [["NUT", "98"], ["TAPE", "93"], ["WIDGET", "97"]]
                      and len(first["ledger"]) == 1 and first["ledger"][0][0:2] == ["B01", expected("B01")]
                      and len(first["spool"]) == 1
                      and first["ledger"][0][2] == first["spool"][0][0]
                      and first["ledger"][0][3] == first["spool"][0][7])
                number = first["ledger"][0][2]
                check("actual spool content and advisory control match the exact-decimal oracle",
                      call("DSPSPLF", f"SPLF({number})")["tables"][0]["rows"][0][1] == expected("B01")
                      and first["control"] == ("B01:" + number).ljust(64))
                close("B01")
                check("explicit retry preserves stock report receipt and original producer", snapshot() == first)

                call("STRCMTCTL")
                call("STRSQL", "UPDATE orddemo.ordstock SET quantity=quantity+1 WHERE sku='NUT'")
                close("OUTER", success=False)
                check("rejected nested close leaves caller transaction active and unchanged",
                      rows("SELECT quantity FROM orddemo.ordstock WHERE sku='NUT'") == [["99"]])
                call("ROLLBACK")
                check("caller can roll back its own unit after rejected close", snapshot() == first)

                call("STRSQL", "INSERT INTO orddemo.orders(batch,ordid,sku,quantity,price) SELECT 'B02',ordid,sku,quantity,price FROM orddemo.orders WHERE batch='B01'")
                call("STRSQL", "UPDATE orddemo.ordstock SET quantity=1 WHERE sku='TAPE'")
                shortage = snapshot()
                close("B02", success=False)
                check("shortage rolls back an earlier SKU decrement and new intent with no output", snapshot() == shortage)
                call("STRSQL", "UPDATE orddemo.ordstock SET quantity=93 WHERE sku='TAPE'")
                close("B02")
                repaired = snapshot()
                check("explicit stock repair permits the same failed batch to close once",
                      repaired["stock"] == [["NUT", "96"], ["TAPE", "86"], ["WIDGET", "94"]]
                      and [row[0] for row in repaired["ledger"]] == ["B01", "B02"]
                      and len(repaired["spool"]) == 2)

                call("STRSQL", "INSERT INTO orddemo.orders(batch,ordid,sku,quantity,price) SELECT 'B03',ordid,sku,quantity,price FROM orddemo.orders WHERE batch='B01'")
                call("DLTOBJ", "OBJ(ORDDEMO/LASTRUN)", "CONFIRM(*YES)")
                close("B03", success=False)
                committed_stock = rows("SELECT sku,quantity FROM orddemo.ordstock ORDER BY sku")
                committed_ledger = rows("SELECT batch,payload,receipt,queueid FROM orddemo.ordclose ORDER BY batch")
                committed_spool = call("WRKSPLF", "OUTQ(ORDDEMO/ORDOUT)")["tables"][0]["rows"]
                check("control failure retains committed stock and report receipt for explicit repair",
                      committed_stock == [["NUT", "94"], ["TAPE", "79"], ["WIDGET", "91"]]
                      and len(committed_ledger) == 3 and committed_ledger[2][2].isdigit()
                      and len(committed_spool) == 3)
                call("CRTDTAARA", "DTAARA(ORDDEMO/LASTRUN)", "TYPE(*CHAR)", "LEN(64)", "VALUE(NONE)")
                close("B03")
                final = snapshot()
                check("repaired control retry never repeats the stock decrement or spool admission",
                      final["stock"] == committed_stock and final["ledger"] == committed_ledger
                      and final["spool"] == committed_spool
                      and final["control"] == ("B03:" + committed_ledger[2][2]).ljust(64))
                missing = snapshot()
                close("MISSING", success=False)
                check("absent persistent orders never fall back to fixed copybook data", snapshot() == missing)
                call("STRSQL", "UPDATE orddemo.orders SET price=20.00 WHERE batch='B01' AND ordid='1001'")
                changed = snapshot()
                close("B01", success=False)
                check("changed PF business input conflicts with immutable close without new effects", snapshot() == changed)
                call("STRSQL", "UPDATE orddemo.orders SET price=19.99 WHERE batch='B01' AND ordid='1001'")
                close("B01")
                input_repaired = snapshot()
                check("explicit input repair restores retry without changing stock or receipts",
                      {k: v for k, v in input_repaired.items() if k != "control"} ==
                      {k: v for k, v in missing.items() if k != "control"}
                      and input_repaired["control"] == ("B01:" + number).ljust(64))
                call("STRSQL", "INSERT INTO orddemo.orders(batch,ordid,sku,quantity,price) VALUES('B04','2001','NUT',1,0.01)")
                close("B04")
                single = snapshot()
                single_report = ("ORDER CLOSE DEMO BATCH B04\nORDER 2001 ITEM NUT QTY 1 NET 0.01\n"
                                 "NET 0.01 TAX 0.00 GROSS 0.01\n")
                check("one PF order drives actual COBOL count quantity price and exact decimal result",
                      single["stock"] == [["NUT", "93"], ["TAPE", "79"], ["WIDGET", "91"]]
                      and single["ledger"][3][0:2] == ["B04", single_report]
                      and call("DSPSPLF", f"SPLF({single['ledger'][3][2]})")["tables"][0]["rows"][0][1] == single_report)
                call("STRSQL", "INSERT INTO orddemo.orders(batch,ordid,sku,quantity,price) SELECT 'B05',ordid,sku,quantity,price FROM orddemo.orders WHERE batch='B01'")
                call("STRSQL", "INSERT INTO orddemo.orders(batch,ordid,sku,quantity,price) VALUES('B05','1004','NUT',1,0.01)")
                too_many = snapshot()
                close("B05", success=False)
                check("four persistent rows fail as a whole instead of truncating the batch", snapshot() == too_many)
                call("DLTSPLF", f"SPLF({number})", "CONFIRM(*YES)")
                cancelled = snapshot()
                close("B01", success=False)
                check("cancelled retained receipt fails without a replacement report or stock change", snapshot() == cancelled)
                if args.concurrency:
                    # Native test gate warms CALL/DB association before taking
                    # a stock lock. It never changes runtime timeouts/quotas.
                    for name, maximum in [("RACERDY", "16"), ("RACEGO", "1")]:
                        call("CRTDTAQ", f"DTAQ(ORDDEMO/{name})", f"MAXLEN({maximum})", "MAXENTRIES(2)", f"MAXBYTES({int(maximum)*2})")
                    gate_source = r"""
#include <stdint.h>
#include <stdio.h>
#include <string.h>
extern uint32_t l400_command_buffer(const unsigned char *,uint32_t);
extern uint32_t l400_result_cstring(uint32_t,uint32_t,uint32_t,unsigned char*,uint32_t,uint32_t*);
extern uint32_t l400_result_message(unsigned char*,uint32_t,uint32_t*);
static int command(const char *s) {
 uint32_t code=l400_command_buffer((const unsigned char*)s,(uint32_t)strlen(s));
 if(code){unsigned char b[2048];uint32_t n=0;if(!l400_result_message(b,sizeof b,&n)&&n<sizeof b)fprintf(stderr,"RACE_RPC %u %.*s\n",code,(int)n,b);}
 return (int)code;
}
int main(void) {
 unsigned char pid[17],token[8];uint32_t n=0;char send[128];
 if(command("RUNSQL SQL('SELECT pg_backend_pid()::text')"))return 10;
 if(l400_result_cstring(0,0,0,pid,sizeof pid,&n)||!n||n>10)return 11;
 for(uint32_t i=0;i<n;i++)if(pid[i]<'0'||pid[i]>'9')return 12;
 int size=snprintf(send,sizeof send,"SNDDTAQ DTAQ(ORDDEMO/RACERDY) MSG('%.*s')",(int)n,pid);
 if(size<0||(unsigned)size>=sizeof send||command(send))return 13;
 if(command("RCVDTAQ DTAQ(ORDDEMO/RACEGO) WAIT(10)"))return 14;
 if(l400_result_message(token,sizeof token,&n)||n!=1||token[0]!='G')return 15;
 return command("CALL PGM(ORDDEMO/ORDRUN) PARM(B06 DB)")?16:0;
}
"""
                    call("CRTSRCPF", "FILE(ORDDEMO/RACESRC)")
                    call("ADDPFM", "FILE(ORDDEMO/RACESRC)", "MBR(RACECALL)", "SRCTYPE(C)")
                    revision = call("L400SRC", "OP(READ)", "FILE(ORDDEMO/RACESRC)", "MBR(RACECALL)")["tables"][0]["rows"][0][1]
                    call("L400SRC", "OP(WRITE)", "FILE(ORDDEMO/RACESRC)", "MBR(RACECALL)", f"REVISION({revision})", "CONTENT('" + gate_source.replace("'", "''") + "')")
                    call("CRTPGM", "PGM(ORDDEMO/RACECALL)", "SRCFILE(ORDDEMO/RACESRC)", "SRCMBR(RACECALL)")
                    call("STRSQL", "INSERT INTO orddemo.orders(batch,ordid,sku,quantity,price) SELECT 'B06',ordid,sku,quantity,price FROM orddemo.orders WHERE batch='B01'")
                    before_race = snapshot()
                    race = {"result": "FAIL", "proof": "native-gate-pg-lock-v1", "submitted_jobs": [], "overlap": None, "blocked_backends": [], "jobq": args.concurrency_jobq or "QBATCH"}
                    report["concurrency"] = race
                    blocker = None
                    def job(number):
                        table = call("WRKJOB", f"JOB({number})")["tables"][0]
                        if len(table["rows"]) != 1:
                            raise ValueError("Ambiguous durable job observation")
                        current = dict(zip(table["columns"], table["rows"][0]))
                        if current["NUMBER"] != number:
                            raise ValueError("Durable job identity changed")
                        return current
                    def queue_count(name):
                        table = call("DSPDTAQ", f"DTAQ(ORDDEMO/{name})")["tables"][0]
                        return dict(zip(table["columns"], table["rows"][0]))["COUNT"]
                    try:
                        for name in ["ORDRACE1", "ORDRACE2"]:
                            response = call("SBMJOB", "CMD(CALL PGM(ORDDEMO/RACECALL))", f"JOB({name})", f"JOBQ({race['jobq']})")
                            number = response["message"].split()[1]
                            if not number.isascii() or not number.isdecimal() or str(int(number)) != number or int(number) <= 0:
                                raise ValueError("Submission receipt missing; inspect retained response, no retry")
                            race["submitted_jobs"].append(number)
                        ready = False
                        deadline = time.monotonic() + 8
                        while time.monotonic() < deadline:
                            observed = [job(number) for number in race["submitted_jobs"]]
                            if concurrent_overlap(observed, session.info["uid"]) and queue_count("RACERDY") == "2":
                                ready = True
                                race["startup_overlap"] = observed
                                break
                            if any(row["STATE"] in {"Completed", "Failed", "Interrupted", "Ended", "Cancelled"} for row in observed):
                                break
                            time.sleep(.05)
                        race["startup_ready"] = ready
                        if ready:
                            backend_pids = [call("RCVDTAQ", "DTAQ(ORDDEMO/RACERDY)")["message"] for _ in range(2)]
                            if len(set(backend_pids)) != 2 or any(not p.isascii() or not p.isdecimal() or str(int(p)) != p or int(p) <= 0 for p in backend_pids):
                                raise ValueError("Gate backend identities are invalid or ambiguous")
                            race["backend_pids"] = backend_pids
                            blocker = Session(args.runtime_socket)
                            def blocker_call(command, *arguments):
                                response = blocker.call(command, *arguments, structured=True)
                                report["commands"].append({"actor": "owned-stock-blocker", "command": command, "arguments": arguments, "response": response})
                                return response
                            blocker_call("STRCMTCTL")
                            race["blocker_pid"] = blocker_call("STRSQL", "SELECT pg_backend_pid()::text")["tables"][0]["rows"][0][0]
                            blocker_call("STRSQL", "SELECT quantity FROM orddemo.ordstock WHERE sku='NUT' FOR UPDATE")
                            for _ in range(2):
                                call("SNDDTAQ", "DTAQ(ORDDEMO/RACEGO)", "MSG(G)")
                            first_wait = None
                            deadline = time.monotonic() + 20
                            while time.monotonic() < deadline:
                                waiting = rows("SELECT p::text,array_to_string(pg_blocking_pids(p),',') FROM unnest(ARRAY[" + ",".join(backend_pids) + "]) p ORDER BY p")
                                observed = [job(number) for number in race["submitted_jobs"]]
                                race["last_lock_observation"] = waiting
                                if any(row[1] for row in waiting) and first_wait is None:
                                    first_wait = time.monotonic()
                                if blocked_workers(waiting, backend_pids, race["blocker_pid"]) and concurrent_overlap(observed, session.info["uid"]):
                                    race["blocked_backends"] = waiting
                                    race["overlap"] = observed
                                    break
                                if first_wait is not None and time.monotonic() - first_wait >= 1.5:
                                    break
                                if any(row["STATE"] in {"Completed", "Failed", "Interrupted", "Ended", "Cancelled"} for row in observed):
                                    break
                                time.sleep(.05)
                            race["observed_lock_wait_seconds"] = None if first_wait is None else time.monotonic() - first_wait
                            blocker_call("ROLLBACK")
                        deadline = time.monotonic() + 30
                        while time.monotonic() < deadline:
                            terminal = [job(number) for number in race["submitted_jobs"]]
                            if all(row["STATE"] in {"Completed", "Failed", "Interrupted", "Ended", "Cancelled"} for row in terminal):
                                break
                            time.sleep(.05)
                        else:
                            raise TimeoutError("Concurrent jobs still pending; preserve job IDs and inspect, no resubmit/cancel")
                        race["terminal"] = terminal
                        logs = {number: call("DSPJOBLOG", f"JOB({number})")["message"] for number in race["submitted_jobs"]}
                        race["job_logs"] = logs
                        after_race = snapshot()
                        race["observed_after_release"] = after_race
                        check("both native workers announce distinct PostgreSQL backends before stock blocking", ready)
                        check("both gate releases were consumed exactly once", queue_count("RACEGO") == "0")
                        check("two current native jobs overlap while both actual PostgreSQL backends wait on owned stock lock", race["overlap"] is not None and bool(race["blocked_backends"]))
                        concurrent_terminals(terminal, logs)
                        receipt = concurrent_effects(before_race, after_race, race["submitted_jobs"], session.info["uid"])
                        check("concurrent same-batch close retains one stock effect intent report and original producer", True)
                        check("concurrent receipt content is the independent decimal oracle", call("DSPSPLF", f"SPLF({receipt})")["tables"][0]["rows"][0][1] == expected("B06"))
                        close("B06")
                        check("explicit post-race retry preserves all business effects and receipts", snapshot() == after_race)
                        race["result"] = "PASS"
                    finally:
                        if blocker is not None:
                            blocker.close()
                report["snapshot"] = snapshot()
            report["result"] = "PASS"
        except Exception as error:
            report["error"] = repr(error)
        finally:
            if session is not None:
                session.close()
            json.dump(report, stream, indent=2)
            stream.write("\n")
        if report["result"] != "PASS":
            raise SystemExit(report.get("error", "FAIL"))


if __name__ == "__main__":
    main()
