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

CONTRACT = "order-entry-v1"

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime-socket", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--verify-restart", type=Path)
    args = parser.parse_args()
    report = {"result": "FAIL", "contract": CONTRACT, "checks": [], "commands": [],
              "scope": "Bounded ORDAPP configured PostgreSQL/C/CL test only; no private fallback, global checkpoint, multiUID, RPG/DSPF/PRTF or installed/full acceptance"}
    session = None
    with args.evidence.open("x") as evidence:
        def check(label, value):
            report["checks"].append({"label": label, "status": "PASS" if value else "FAIL"})
            print(("PASS " if value else "FAIL ") + label, flush=True)
            if not value: raise AssertionError(label)
        def call(command, *arguments, success=True):
            response = session.call(command, *arguments, succeeds=success, structured=True)
            report["commands"].append({"command": command, "arguments": arguments, "response": response})
            return response
        def rows(statement): return call("STRSQL", statement)["tables"][0]["rows"]
        def snapshot():
            return {"customers":rows("SELECT cid,name,active FROM ordapp.customer ORDER BY cid"),
                    "articles":rows("SELECT sku,name,price,active FROM ordapp.articles ORDER BY sku"),
                    "stock":rows("SELECT sku,qty FROM ordapp.stock ORDER BY sku"),
                    "headers":rows("SELECT oid,cid,rev,net,lines,state FROM ordapp.ordhdr ORDER BY oid"),
                    "lines":rows("SELECT oid,sku,qty,price,amount FROM ordapp.ordline ORDER BY oid,sku"),
                    "movements":rows("SELECT oid,rev,sku,oldq,newq,delta,balance FROM ordapp.ordmove ORDER BY oid,rev,sku"),
                    "ids":{n:call("DSPOBJD",f"OBJ(ORDAPP/{n})")["tables"][0]["rows"][0][11]
                           for n in ["CUSTOMER","ARTICLES","STOCK","ORDHDR","ORDLINE","ORDMOVE","ORDSRC","ORDPUT","ORDRUN"]}}
        def put(oid,cid,rev,items,success=True):
            return call("CALL","PGM(ORDAPP/ORDRUN)",f"PARM({oid} {cid} {rev} '{items}')",success=success)
        try:
            session = Session(args.runtime_socket)
            report["runtime_peer"] = runtime_peer(session.socket)
            if args.verify_restart:
                prior = json.loads(args.verify_restart.read_text())
                if prior.get("result")!="PASS" or prior.get("contract")!=CONTRACT: raise ValueError("Same successful contract required")
                require_new_runtime(prior["runtime_peer"],report["runtime_peer"])
                report["snapshot"]=snapshot()
                check("a new runtime reopens exact master/header/detail/stock/movements and object IDs without replay",report["snapshot"]==prior["snapshot"])
            else:
                before=snapshot()
                check("unused installed namespace and explicit stock seed required",not before["headers"] and not before["lines"] and not before["movements"] and before["stock"]==[["NUT","100"],["TAPE","100"],["WIDGET","100"]])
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
                call("STRSQL","UPDATE ordapp.articles SET price=2.00 WHERE sku='NUT'")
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
                report["snapshot"]=snapshot()
            report["result"]="PASS"
        except Exception as error: report["error"]=repr(error)
        finally:
            if session is not None: session.close()
            json.dump(report,evidence,indent=2);evidence.write("\n")
    if report["result"]!="PASS": raise SystemExit(report.get("error","FAIL"))

if __name__=="__main__": main()
