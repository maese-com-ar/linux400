#!/usr/bin/env python3
"""Prepared configured-runtime ORDAPP integration. Never starts/configures services.
Requires a NEW installed ORDAPP in a dedicated PostgreSQL test runtime. Mutation
is explicit; --verify-restart is read-only and requires a different runtime peer.
"""
import argparse
import json
from pathlib import Path
from order_close_observations import runtime_peer, require_new_runtime
from test_runtime_database import Session

CONTRACT = "order-entry-lifecycle-v3"

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime-socket", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--verify-restart", type=Path)
    args = parser.parse_args()
    report = {"result": "FAIL", "contract": CONTRACT, "checks": [], "commands": [],
              "scope": "Bounded ORDAPP configured PostgreSQL/C/CL test only; no private fallback, global checkpoint, multiUID, RPG/DSPF/PRTF or installed/full acceptance"}
    session = metadata = None
    with args.evidence.open("x") as evidence:
        def checkpoint():
            # This newly reserved file remains FAIL until the entire phase ends.
            # Preserve completed observations even if the outer harness dies.
            evidence.seek(0);json.dump(report,evidence,indent=2)
            evidence.truncate();evidence.flush()
        checkpoint()
        def check(label, value):
            report["checks"].append({"label": label, "status": "PASS" if value else "FAIL"})
            print(("PASS " if value else "FAIL ") + label, flush=True)
            checkpoint()
            if not value: raise AssertionError(label)
        def call(command, *arguments, success=True):
            # Keep a fixed, unbound catalog observer. All data, calls and transaction
            # controls must continue to use the original SQL job, even on error.
            client = metadata if command == "DSPOBJD" else session
            response = client.call(command, *arguments, succeeds=success, structured=True)
            report["commands"].append({"command": command, "arguments": arguments, "response": response,
                                       "job": "catalog" if client is metadata else "application"})
            return response
        def rows(statement): return call("STRSQL", statement)["tables"][0]["rows"]
        def snapshot():
            return {"customers":rows("SELECT cid,name,active,rev FROM ordapp.customer ORDER BY cid"),
                    "articles":rows("SELECT sku,name,price,active,rev FROM ordapp.articles ORDER BY sku"),
                    "stock":rows("SELECT sku,qty FROM ordapp.stock ORDER BY sku"),
                    "receipts":rows("SELECT rid,sku,qty,balance FROM ordapp.stkmove ORDER BY rid"),
                    "terminal":rows("SELECT oid,action,base,rev,cid,net,lines FROM ordapp.ordend ORDER BY oid"),
                    "headers":rows("SELECT oid,cid,rev,net,lines,state FROM ordapp.ordhdr ORDER BY oid"),
                    "lines":rows("SELECT oid,sku,qty,price,amount FROM ordapp.ordline ORDER BY oid,sku"),
                    "movements":rows("SELECT oid,rev,sku,oldq,newq,delta,balance FROM ordapp.ordmove ORDER BY oid,rev,sku"),
                    "ids":{n:call("DSPOBJD",f"OBJ(ORDAPP/{n})")["tables"][0]["rows"][0][11]
                           for n in ["CUSTOMER","ARTICLES","STOCK","STKMOVE","ORDHDR","ORDLINE","ORDMOVE","ORDSRC","ORDPUT","ORDRUN","MASPUT","MASTRUN","RECEIVE","ORDEND","ENDPUT","ENDRUN"]}}
        def put(oid,cid,rev,items,success=True):
            return call("CALL","PGM(ORDAPP/ORDRUN)",f"PARM({oid} {cid} {rev} '{items}')",success=success)
        def master(kind, ident, rev, name, active, price="0.00", success=True):
            literal="'"+name.replace("'","''")+"'"
            return call("CALL","PGM(ORDAPP/MASTRUN)",f"PARM({kind} {ident} {rev} {literal} {active} {price})",success=success)
        def receive(rid,sku,qty,success=True):
            return call("CALL","PGM(ORDAPP/RECEIVE)",f"PARM({rid} {sku} {qty})",success=success)
        def end(action,oid,revision,success=True):
            return call("CALL","PGM(ORDAPP/ENDRUN)",f"PARM({action} {oid} {revision})",success=success)
        try:
            session = Session(args.runtime_socket)
            report["runtime_peer"] = runtime_peer(session.socket)
            metadata = Session(args.runtime_socket)
            check("catalog observer and application use the same runtime",
                  runtime_peer(metadata.socket) == report["runtime_peer"])
            if args.verify_restart:
                prior = json.loads(args.verify_restart.read_text())
                if prior.get("result")!="PASS" or prior.get("contract")!=CONTRACT: raise ValueError("Same successful contract required")
                require_new_runtime(prior["runtime_peer"],report["runtime_peer"])
                report["snapshot"]=snapshot()
                check("a new runtime reopens exact master/header/detail/stock/movements and object IDs without replay",report["snapshot"]==prior["snapshot"])
            else:
                before=snapshot()
                check("unused installed namespace and explicit stock seed required",not before["headers"] and not before["lines"] and not before["movements"] and not before["receipts"] and not before["terminal"] and before["stock"]==[["NUT","100"],["TAPE","100"],["WIDGET","100"]])
                put("O1","C1",0,"TAPE:7,NUT:2")
                first=snapshot()
                check("create atomically publishes exact header/detail and negative stock movements",first["headers"]==[["O1","C1","1","3.20","2","OPEN"]] and first["lines"]==[["O1","NUT","2","1.25","2.50"],["O1","TAPE","7","0.10","0.70"]] and first["stock"]==[["NUT","98"],["TAPE","93"],["WIDGET","100"]] and first["movements"]==[["O1","1","NUT","0","2","-2","98"],["O1","1","TAPE","0","7","-7","93"]])
                put("O1","C1",0,"NUT:2,TAPE:7",False)
                check("repeated create cannot adopt/reapply a confirmed identifier",snapshot()==first)
                put("O1","C1",2,"NUT:1",False)
                check("stale revision never changes committed state",snapshot()==first)
                put("O1","C2",1,"WIDGET:1,NUT:3")
                edited=snapshot()
                check("edit returns removed stock, consumes only quantity deltas and changes customer/revision",edited["headers"]==[["O1","C2","2","23.74","2","OPEN"]] and edited["stock"]==[["NUT","97"],["TAPE","100"],["WIDGET","99"]] and edited["movements"]==first["movements"]+[["O1","2","NUT","2","3","-1","97"],["O1","2","TAPE","7","0","7","100"],["O1","2","WIDGET","0","1","-1","99"]])
                master("A","NUT",1,"Reference nut","Y","2.00")
                put("O1","C2",2,"NUT:3,WIDGET:1")
                repriced=snapshot()
                check("explicit edit snapshots current exact article prices without inventory movements for unchanged quantities",repriced["headers"]==[["O1","C2","3","25.99","2","OPEN"]] and repriced["stock"]==edited["stock"] and repriced["movements"]==edited["movements"] and repriced["lines"]==[["O1","NUT","3","2.00","6.00"],["O1","WIDGET","1","19.99","19.99"]])
                put("O2","C1",0,"NUT:1,WIDGET:1000",False)
                check("shortage after earlier header/stock/movement writes rolls back the entire new order",snapshot()==repriced)
                call("STRCMTCTL")
                call("STRSQL","UPDATE ordapp.stock SET qty=qty+1 WHERE sku='NUT'")
                put("O1","C2",3,"NUT:1",False)
                check("nested order entry leaves the caller unit active and unchanged",rows("SELECT qty FROM ordapp.stock WHERE sku='NUT'")==[["98"]])
                call("ROLLBACK")
                check("caller can roll back its own unit",snapshot()==repriced)
                table=call("DSPPFM","FILE(ORDAPP/ORDHDR)")["tables"][0]
                native=[dict(zip(table["columns"],r)) for r in table["rows"]]
                check("native PF sees the same exact SQL header",any(r.get("OID")=="O1" and r.get("NET")=="25.99" and r.get("REV")=="3" for r in native))
                master("C","C3",0,"O'Brien customer","Y")
                master("A","BOLT",0,"Reference bolt","Y","2.35")
                masters=snapshot()
                check("new masters have revision one and article creates its own zero stock",[r for r in masters["customers"] if r[0]=="C3"]==[["C3","O'Brien customer","Y","1"]] and [r for r in masters["articles"] if r[0]=="BOLT"]==[["BOLT","Reference bolt","2.35","Y","1"]] and [r for r in masters["stock"] if r[0]=="BOLT"]==[["BOLT","0"]])
                receive("R01","BOLT",10)
                received=snapshot()
                check("receipt commits stock and unique historical balance together",received["receipts"]==[["R01","BOLT","10","10"]] and [r for r in received["stock"] if r[0]=="BOLT"]==[["BOLT","10"]])
                receive("R01","BOLT",10,False)
                check("duplicate receipt does not add stock or replace its result",snapshot()==received)
                receive("R02","BOLT",2147483647,False)
                check("overflow after receipt admission rolls back its identifier and stock",snapshot()==received)
                master("A","BOLT",0,"Overwrite","Y","1.00",False)
                check("duplicate article cannot replace master or reset stock",snapshot()==received)
                put("O3","C3",0,"BOLT:2,NUT:1")
                ordered=snapshot()
                check("order consumes the new receipt-backed article with the same exact master prices",[r for r in ordered["headers"] if r[0]=="O3"]==[["O3","C3","1","6.70","2","OPEN"]] and [r for r in ordered["stock"] if r[0]=="BOLT"]==[["BOLT","8"]] and ordered["receipts"]==received["receipts"])
                master("C","C3",1,"O'Brien customer","N")
                disabled=snapshot()
                put("O4","C3",0,"BOLT:1",False)
                check("deactivation keeps referenced customer identity and rejects new orders",snapshot()==disabled and [r for r in disabled["customers"] if r[0]=="C3"]==[["C3","O'Brien customer","N","2"]])
                master("C","C3",2,"O'Brien customer","Y")
                master("A","BOLT",1,"Reference bolt","N","2.40")
                disabled=snapshot()
                put("O3","C3",1,"BOLT:2,NUT:1",False)
                check("deactivation preserves stock and existing lines while rejecting edits requiring that article",snapshot()==disabled and disabled["stock"]==ordered["stock"] and disabled["lines"]==ordered["lines"])
                master("A","BOLT",2,"Reference bolt","Y","2.40")
                put("O3","C3",1,"BOLT:2,NUT:1")
                final=snapshot()
                check("reactivation and explicit edit reprice without consuming stock twice",[r for r in final["headers"] if r[0]=="O3"]==[["O3","C3","2","6.80","2","OPEN"]] and final["stock"]==ordered["stock"] and final["movements"]==ordered["movements"])
                master("C","C3",1,"Stale","Y",success=False)
                master("A","BOLT",1,"Stale","Y","9.99",False)
                check("stale master edits preserve the concurrent revision and all business data",snapshot()==final)
                call("STRCMTCTL")
                call("STRSQL","UPDATE ordapp.stock SET qty=qty+1 WHERE sku='BOLT'")
                master("C","C3",3,"Outer","Y",success=False)
                receive("R03","BOLT",1,False)
                end("CLOSE","O3",2,False)
                check("master, receipt and terminal rejection leave caller unit active",rows("SELECT qty FROM ordapp.stock WHERE sku='BOLT'")==[["9"]])
                call("ROLLBACK")
                check("caller rolls back its own unit after master and receipt rejection",snapshot()==final)
                master("C","C2",1,"Reference customer two","N")
                master("A","WIDGET",1,"Reference widget","N","19.99")
                before_cancel=snapshot()
                end("CANCEL","O1",3)
                canceled=snapshot()
                check("cancel inactive-master order returns snapshot quantities once and preserves detail/net",[r for r in canceled["headers"] if r[0]=="O1"]==[["O1","C2","4","25.99","2","CANCELED"]] and canceled["lines"]==before_cancel["lines"] and canceled["terminal"]==[["O1","CANCEL","3","4","C2","25.99","2"]] and canceled["stock"]==[["BOLT","8"],["NUT","99"],["TAPE","100"],["WIDGET","100"]] and [r for r in canceled["movements"] if r[0]=="O1" and r[1]=="4"]==[["O1","4","NUT","3","0","3","99"],["O1","4","WIDGET","1","0","1","100"]])
                end("CANCEL","O1",3)
                check("repeating exact cancellation receipt has no business/catalog changes",snapshot()==canceled)
                end("CLOSE","O1",3,False)
                end("CANCEL","O1",4,False)
                put("O1","C2",4,"NUT:1",False)
                check("canceled order cannot change action/base or reopen through edit",snapshot()==canceled)
                end("CLOSE","O3",1,False)
                check("stale close cannot change stock or ledger",snapshot()==canceled)
                end("CLOSE","O3",2)
                closed=snapshot()
                check("close fixes revision and receipt without a second stock debit or movement",[r for r in closed["headers"] if r[0]=="O3"]==[["O3","C3","3","6.80","2","CLOSED"]] and closed["stock"]==canceled["stock"] and closed["movements"]==canceled["movements"] and closed["lines"]==canceled["lines"] and [r for r in closed["terminal"] if r[0]=="O3"]==[["O3","CLOSE","2","3","C3","6.80","2"]])
                end("CLOSE","O3",2)
                check("repeating exact close receipt has no business/catalog changes",snapshot()==closed)
                end("CANCEL","O3",2,False)
                put("O3","C3",3,"BOLT:1",False)
                check("closed order cannot cancel or reopen through edit",snapshot()==closed)
                master("A","WIDGET",2,"Reference widget","Y","19.99")
                put("O5","C1",0,"NUT:1,WIDGET:1")
                call("STRSQL","UPDATE ordapp.stock SET qty=2147483647 WHERE sku='WIDGET'")
                overflow=snapshot()
                end("CANCEL","O5",1,False)
                check("cancel overflow after first stock return rolls back prior stock/movement and terminal receipt",snapshot()==overflow)
                call("STRSQL","UPDATE ordapp.stock SET qty=99 WHERE sku='WIDGET'")
                end("CANCEL","O5",1)
                repaired=snapshot()
                check("explicit stock repair permits one complete cancellation with conserved business stock",[r for r in repaired["headers"] if r[0]=="O5"]==[["O5","C1","2","21.99","2","CANCELED"]] and repaired["stock"]==closed["stock"] and [r for r in repaired["terminal"] if r[0]=="O5"]==[["O5","CANCEL","1","2","C1","21.99","2"]])
                end("CANCEL","O5",1)
                check("repaired cancellation receipt replays without repeating returns",snapshot()==repaired)
                report["snapshot"]=snapshot()
            report["result"]="PASS"
        except Exception as error: report["error"]=repr(error)
        finally:
            if metadata is not None: metadata.close()
            if session is not None: session.close()
            checkpoint()
    if report["result"]!="PASS": raise SystemExit(report.get("error","FAIL"))

if __name__=="__main__": main()
