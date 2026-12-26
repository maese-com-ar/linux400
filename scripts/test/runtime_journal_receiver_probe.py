"""Sealed event copies and manual retention in actual disposable PostgreSQL."""
from runtime_journal_probe import after_reduction, inspect


def command(session, file, op, *options, succeeds=True):
    return session.call("L400JRNRCV", f"FILE({file})", f"OP({op})", *options, structured=True, succeeds=succeeds)


def create(session, file, name):
    table = command(session, file, "CREATE", f"RCV({name})")["tables"][0]
    return dict(zip(table["columns"], table["rows"][0]))


def remove(session, file, name, id, succeeds=True):
    return command(session, file, "DELETE", f"RCV({name})", f"RCVID({id})", "CONFIRM(*YES)", succeeds=succeeds)


def rows(session, file, history=False, *options):
    tables = command(session, file, "HISTORY" if history else "LIST", *options)["tables"]
    return tables[0], dict(zip(tables[1]["columns"], tables[1]["rows"][0]))


def exercise(owner, connect, admin, check):
    file = "QGPL/RCVSRC"
    for name in ["RCVSRC", "RCVOTHER", "RCVEMPTY", "RCVCAP", "RCVCOUNT"]:
        owner.call("CRTPF", f"FILE(QGPL/{name})")
    empty = create(owner, "QGPL/RCVEMPTY", "EMPTY")
    check("receiver empty capture has exact empty manifest", empty["ENTRIES"] == "0" and empty["FIRST_SEQUENCE"] is None and empty["LAST_SEQUENCE"] is None)
    check("receiver empty metadata query remains structured", inspect(owner, "QGPL/RCVEMPTY", f"RCVID({empty['RCVID']})")[0]["rows"], [])
    remove(owner, "QGPL/RCVEMPTY", "EMPTY", empty["RCVID"])
    check("receiver empty retention leaves creation and deletion manifests", [r[3] for r in rows(owner, "QGPL/RCVEMPTY", True)[0]["rows"]], ["CREATE", "DELETE"])
    owner.write(file, {"KEY": "A", "DATA": "before"})
    owner.write(file, {"DATA": "after"}, "RRN(1)")
    owner.call("ADDPFM", f"FILE({file})", "MBR(LATE)")
    pending = connect()
    pending.call("STRCMTCTL")
    pending.write(file, {"KEY": "LATE", "DATA": "not committed at capture"}, "MBR(LATE)")
    base = create(owner, file, "BASE")
    id = base["RCVID"]
    baseline = inspect(owner, file, f"RCVID({id})")[0]["rows"]
    check("receiver excludes a genuinely pending writer and seals committed events", base["ENTRIES"] == "2" and [r[6] for r in baseline] == ["INSERT", "UPDATE"])
    check("receiver creator is the authenticated numeric UID and job", base["CREATED_UID"] == str(owner.info["uid"]) and base["CREATED_JOB"] == owner.info["job_id"] and base["STATE"] == "SEALED")
    check("receiver retains exact internal before after images and transaction metadata", admin(f"SELECT count(*) FROM l400_catalog.journal_receiver_entries e JOIN l400_catalog.journal j USING(sequence) WHERE e.receiver_id={id} AND (e.before_image IS DISTINCT FROM j.before_image OR e.after_image IS DISTINCT FROM j.after_image OR e.transaction_id<>j.transaction_id OR e.actor<>j.actor OR e.recorded_at<>j.recorded_at)"), "0")
    pending.call("COMMIT")
    pending.close()
    check("receiver remains immutable when an earlier snapshot omitted a late commit", inspect(owner, file, f"RCVID({id})")[0]["rows"] == baseline and len(inspect(owner, file)[0]["rows"]) == 3)
    keep = create(owner, file, "KEEP")
    keep_rows = inspect(owner, file, f"RCVID({keep['RCVID']})")[0]["rows"]
    check("receiver second independent capture includes late commit without claiming continuity", len(keep_rows), 3)
    command(owner, file, "CREATE", "RCV(BASE)", succeeds=False)
    check("receiver duplicate name never replaces a sealed capture", inspect(owner, file, f"RCVID({id})")[0]["rows"], baseline)
    other = create(owner, "QGPL/RCVOTHER", "BASE")
    owner.call("L400DSPJRN", "FILE(QGPL/RCVOTHER)", f"RCVID({id})", succeeds=False)
    remove(owner, "QGPL/RCVOTHER", "BASE", id, succeeds=False)
    check("receiver identity is scoped to its actual PF even with a matching name", int(other["RCVID"]) != int(id))
    for op, args in [("CREATE", ["RCV(BAD)", "AGE(1)"]), ("DELETE", ["RCV(BASE)", f"RCVID({id})"]), ("DELETE", ["RCV(BASE)", f"RCVID({id})", "CONFIRM(*NO)"]), ("LIST", ["MAXENT(129)"]), ("HISTORY", ["FROMID(0)"]), ("PURGE", [])]:
        command(owner, file, op, *args, succeeds=False)
    for name in ["QGPL/NOSUCHPF", "QTEMP/RCVPRIVATE"]:
        if name.startswith("QTEMP"):
            owner.call("CRTPF", f"FILE({name})")
        command(owner, name, "CREATE", "RCV(BAD)", succeeds=False)
    owner.call("CRTLF", "FILE(QGPL/RCVLF)", f"SRCFILE({file})", "KEY(KEY)")
    command(owner, "QGPL/RCVLF", "CREATE", "RCV(BAD)", succeeds=False)
    owner.call("DLTOBJ", "OBJ(QGPL/RCVLF)", "OBJTYPE(*FILE)", "CONFIRM(*YES)")
    check("receiver rejects unsupported policy unreviewed deletion bad bounds LF QTEMP and absent PF", True)
    owner.call("STRCMTCTL")
    command(owner, file, "CREATE", "RCV(TX)", succeeds=False)
    remove(owner, file, "BASE", id, succeeds=False)
    check("receiver read-only operations preserve caller commitment control", rows(owner, file)[1]["COUNT"], "2")
    owner.call("ROLLBACK")
    first, page = rows(owner, file, False, "MAXENT(1)")
    tail, tail_page = rows(owner, file, False, f"FROMID({page['NEXT_FROMID']})")
    check("receiver LIST has finite inclusive pagination", first["rows"][0][0] == id and len(tail["rows"]) == 1 and tail["rows"][0][0] == keep["RCVID"] and tail_page["HAS_MORE"] == "NO")
    source_count = admin(f"SELECT count(*) FROM l400_catalog.journal WHERE object_id={base['OBJECT_ID']}")
    remove(owner, file, "WRONG", id, succeeds=False)
    remove(owner, file, "BASE", id)
    owner.call("L400DSPJRN", f"FILE({file})", f"RCVID({id})", succeeds=False)
    check("receiver retention deletes only its sealed copy and preserves source journal", admin(f"SELECT count(*) FROM l400_catalog.journal WHERE object_id={base['OBJECT_ID']}"), source_count)
    again = create(owner, file, "BASE")
    remove(owner, file, "BASE", id, succeeds=False)
    check("receiver recreated name gets a new ID and stale confirmation cannot delete it", int(again["RCVID"]) > int(id))
    remove(owner, file, "BASE", again["RCVID"])
    denied = owner.call("DLTOBJ", f"OBJ({file})", "OBJTYPE(*FILE)", "CONFIRM(*YES)", succeeds=False)
    check("receiver dependency prevents PF deletion without dropping its SQL view or data", "retained journal receivers" in denied["message"] and "after" in owner.call("DSPPFM", f"FILE({file})")["message"])
    owner.call("CPYOBJ", f"OBJ({file})", "TOOBJ(QGPL/RCVCOPY)")
    check("receiver is never inherited by a copied PF", rows(owner, "QGPL/RCVCOPY")[0]["rows"], [])

    # Constraint failure after manifest allocation must roll the entire capture back.
    sequence, actor = baseline[0][0], baseline[0][7]
    before_events = admin(f"SELECT count(*) FROM l400_catalog.journal_receiver_events WHERE object_id={base['OBJECT_ID']}")
    try:
        admin(f"UPDATE l400_catalog.journal SET actor='' WHERE sequence={sequence}")
        command(owner, file, "CREATE", "RCV(CORRUPT)", succeeds=False)
    finally:
        admin(f"UPDATE l400_catalog.journal SET actor='{actor}' WHERE sequence={sequence}")
    check("receiver failed capture publishes neither partial copy nor lifecycle event", admin("SELECT count(*) FROM l400_catalog.journal_receivers WHERE name='CORRUPT'") == "0" and admin(f"SELECT count(*) FROM l400_catalog.journal_receiver_events WHERE object_id={base['OBJECT_ID']}") == before_events)
    owner.sql("INSERT INTO qgpl.rcvcount(key,data) SELECT i::text,'bounded' FROM generate_series(1,4097) i")
    command(owner, "QGPL/RCVCOUNT", "CREATE", "RCV(TOOMANY)", succeeds=False)
    owner.call("CRTPF", "FILE(QGPL/RCVBYTES)", "FIELDS(KEY:CHAR:80,DATA:CHAR:1048576)")
    owner.sql("INSERT INTO qgpl.rcvbytes(key,data) SELECT i::text,repeat('x',1000000) FROM generate_series(1,17) i")
    command(owner, "QGPL/RCVBYTES", "CREATE", "RCV(TOOBIG)", succeeds=False)
    check("receiver event and logical-byte caps reject whole snapshots without truncation", admin("SELECT count(*) FROM l400_catalog.journal_receivers WHERE name IN ('TOOMANY','TOOBIG')"), "0")
    limited = [create(owner, "QGPL/RCVCAP", f"LIMIT{i}") for i in range(32)]
    command(owner, "QGPL/RCVCAP", "CREATE", "RCV(OVERFLOW)", succeeds=False)
    check("receiver capacity never evicts an existing snapshot", rows(owner, "QGPL/RCVCAP")[1]["COUNT"], "32")
    for item in limited:
        remove(owner, "QGPL/RCVCAP", item["RCV"], item["RCVID"])
    check("receiver explicit retention frees capacity", create(owner, "QGPL/RCVCAP", "AFTER")["ENTRIES"], "0")
    hist, page = rows(owner, "QGPL/RCVCAP", True, "MAXENT(1)")
    rest, last = rows(owner, "QGPL/RCVCAP", True, f"FROMID({page['NEXT_FROMID']})")
    check("receiver lifecycle history remains after removal and paginates explicitly", len(hist["rows"]) == 1 and len(rest["rows"]) == 64 and last["HAS_MORE"] == "NO")
    # Rename preserves the actual binding while the capture name remains historical.
    owner.call("RNMOBJ", "OBJ(QGPL/RCVOTHER)", "NEWNAME(RCVRENAMED)")
    renamed = rows(owner, "QGPL/RCVRENAMED")[0]
    check("receiver follows stable PF identity and retains capture-time name after rename", dict(zip(renamed["columns"], renamed["rows"][0]))["CAPTURED_FILE"], "RCVOTHER")
    remove(owner, "QGPL/RCVRENAMED", "BASE", other["RCVID"])
    owner.call("DLTOBJ", "OBJ(QGPL/RCVRENAMED)", "OBJTYPE(*FILE)", "CONFIRM(*YES)")
    check("receiver completed retention permits subsequent PF deletion", True)
    return {"file": file, "receiver": keep, "rows": keep_rows, "source_count": source_count,
            "history": rows(owner, file, True)[0]}


def verify_reopened(session, state, admin, check, crash=False):
    prefix = "receiver PostgreSQL crash" if crash else "receiver runtime restart"
    check(prefix + " preserves sealed event metadata and original roles", inspect(session, state["file"], f"RCVID({state['receiver']['RCVID']})")[0]["rows"], state["rows"])
    check(prefix + " preserves lifecycle history and source journal", rows(session, state["file"], True)[0] == state["history"] and admin(f"SELECT count(*) FROM l400_catalog.journal WHERE object_id={state['receiver']['OBJECT_ID']}") == state["source_count"])
    check(prefix + " preserves exact internal before after images", admin(f"SELECT count(*) FROM l400_catalog.journal_receiver_entries e JOIN l400_catalog.journal j USING(sequence) WHERE e.receiver_id={state['receiver']['RCVID']} AND (e.before_image IS DISTINCT FROM j.before_image OR e.after_image IS DISTINCT FROM j.after_image OR e.transaction_id<>j.transaction_id OR e.actor<>j.actor OR e.recorded_at<>j.recorded_at)"), "0")


def exercise_programs(session, state, check):
    session.call("CRTSRCPF", "FILE(QGPL/RCVPROGS)")

    def compile(name, kind, source):
        session.call("ADDPFM", "FILE(QGPL/RCVPROGS)", f"MBR({name})", f"SRCTYPE({kind})")
        revision = session.call("L400SRC", "OP(READ)", "FILE(QGPL/RCVPROGS)", f"MBR({name})", structured=True)["tables"][0]["rows"][0][1]
        literal = "'" + source.replace("'", "''") + "'"
        session.call("L400SRC", "OP(WRITE)", "FILE(QGPL/RCVPROGS)", f"MBR({name})", f"CONTENT({literal})", f"REVISION({revision})")
        session.call("CRTPGM" if kind == "C" else "CRTCLPGM", f"PGM(QGPL/{name})", "SRCFILE(QGPL/RCVPROGS)", f"SRCMBR({name})")

    compile("RCVC", "C", r'''
#include <stdint.h>
#include <stdio.h>
#include <string.h>
extern uint32_t l400_command_buffer(const unsigned char*,uint32_t);
extern uint32_t l400_result_field(uint32_t,uint32_t,uint32_t,unsigned char*,uint32_t,uint32_t*);
static int command(const char *s) { return l400_command_buffer((const unsigned char*)s,strlen(s)); }
int main(void) {
 if(command("L400JRNRCV FILE(QGPL/RCVSRC) OP(CREATE) RCV(NATIVE)")) return 1;
 unsigned char id[32]; uint32_t length=0;
 if(l400_result_field(0,0,0,id,sizeof(id),&length) || !length || length>=sizeof(id)) return 2;
 id[length]=0;
 char request[256];
 snprintf(request,sizeof(request),"L400JRNRCV FILE(QGPL/RCVSRC) OP(DELETE) RCV(NATIVE) RCVID(%s) CONFIRM(*YES)",id);
 if(command(request)) return 3;
 unsigned char result[32];
 if(l400_result_field(0,0,3,result,sizeof(result),&length) || length!=7 || memcmp(result,"DELETED",7)) return 4;
 puts("C-RECEIVER-RETENTION-OK"); return 0;
}
''')
    compile("RCVCL", "CLP", "PGM\nL400JRNRCV FILE(QGPL/RCVSRC) OP(LIST) MAXENT(1)\nSNDPGMMSG MSG('CL-RECEIVER-LIST-OK')\nENDPGM\n")
    check("receiver actual C CALL captures reviews ID and explicitly retires through ABI", "C-RECEIVER-RETENTION-OK" in session.call("CALL", "PGM(QGPL/RCVC)")["message"])
    check("receiver actual CL CALL uses shared metadata dispatch", "CL-RECEIVER-LIST-OK" in session.call("CALL", "PGM(QGPL/RCVCL)")["message"])
    state["history"] = rows(session, state["file"], True)[0]


def exercise_authorities(owner, factory, admin, check):
    from runtime_journal_recovery_probe import recover
    file = "QGPL/RCVACL"
    owner.call("CRTPF", f"FILE({file})")
    owner.write(file, {"KEY": "OWNER", "DATA": "private"})
    boot = create(owner, file, "BOOT")
    owner.call("GRTOBJAUT", f"OBJ({file})", "OBJTYPE(*FILE)", "USER(*PUBLIC)", "AUT(*USE)")
    peer = factory(65534)
    for op in ["LIST", "HISTORY"]:
        command(peer, file, op, succeeds=False)
    command(peer, file, "CREATE", "RCV(DENIED)", succeeds=False)
    remove(peer, file, "BOOT", boot["RCVID"], succeeds=False)
    peer.call("L400DSPJRN", f"FILE({file})", f"RCVID({boot['RCVID']})", succeeds=False)
    recover(peer, file, boot, "QTEMP/UNAUTH", succeeds=False)
    check("receiver cross-UID USE cannot read create or retire retained history", True)
    for level in ["*CHANGE", "*ALL"]:
        owner.call("GRTOBJAUT", f"OBJ({file})", "OBJTYPE(*FILE)", "USER(NOBODY)", f"AUT({level})")
        if level == "*CHANGE":
            command(peer, file, "CREATE", "RCV(DENIED)", succeeds=False)
            command(peer, file, "LIST", succeeds=False)
            recover(peer, file, boot, "QTEMP/UNAUTH", succeeds=False)
    own = create(peer, file, "PEER")
    private = recover(peer, file, boot, "QTEMP/REVIEW")
    check("only cross-UID ALL can recover a sealed snapshot in the caller job",
          private["RECORDS"] == "1" and private["TOFILE"] == "QTEMP/REVIEW")
    check("receiver cross-UID ALL capture records actual peer UID and job", own["CREATED_UID"] == "65534" and own["CREATED_JOB"] == peer.info["job_id"])
    for table in ["journal_receivers", "journal_receiver_entries", "journal_receiver_events"]:
        peer.call("STRSQL", f"SELECT * FROM l400_catalog.{table}", succeeds=False)
    check("receiver user SQL has no additional private table privileges", True)
    owner.call("GRTOBJAUT", f"OBJ({file})", "OBJTYPE(*FILE)", "USER(NOBODY)", "AUT(*USE)")
    peer = after_reduction(peer, factory, lambda p: command(p, file, "LIST", succeeds=False),
                           "receiver reduction despite earlier capture ownership", check)
    recover(peer, file, own, "QTEMP/DENIED", succeeds=False)
    owner.call("GRTOBJAUT", f"OBJ({file})", "OBJTYPE(*FILE)", "USER(NOBODY)", "AUT(*ALL)")
    peer.close()
    return {"file": file, "boot": boot, "peer": own}


def verify_authorities_reopened(owner, factory, state, check):
    peer = factory(65534)
    check("receiver cross-UID authority and captures survive restart", rows(peer, state["file"])[1]["COUNT"], "2")
    remove(peer, state["file"], "BOOT", state["boot"]["RCVID"])
    history = rows(owner, state["file"], True)[0]
    check("receiver ALL can retire another creator copy with exact durable deletion actor", history["rows"][-1][3] == "DELETE" and history["rows"][-1][8] == "65534" and history["rows"][-1][9] == peer.info["job_id"])
    owner.call("RVKOBJAUT", f"OBJ({state['file']})", "OBJTYPE(*FILE)", "USER(NOBODY)", "AUT(*ALL)")
    peer = after_reduction(peer, factory, lambda p: command(p, state["file"], "HISTORY", succeeds=False),
                           "receiver revocation after restart", check)
    peer.close()
