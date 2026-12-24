"""Actual PostgreSQL journal observations; not receiver/replay acceptance."""


def inspect(session, file="QGPL/JRNOBS", *options):
    response = session.call("L400DSPJRN", f"FILE({file})", *options, structured=True)
    entries, page = response["tables"]
    return entries, dict(zip(page["columns"], page["rows"][0]))


def exercise(owner, connect, admin, check, disconnect_retaining_role):
    owner.call("CRTPF", "FILE(QGPL/JRNOBS)")
    owner.call("CRTPF", "FILE(QGPL/JRNOTHER)")
    owner.call("CRTLF", "FILE(QGPL/JRNLF)", "SRCFILE(QGPL/JRNOBS)", "KEY(KEY)")
    owner.call("CRTPF", "FILE(QTEMP/JRNTEMP)")
    entries, page = inspect(owner)
    check("journal empty page is explicit and finite", entries["rows"] == [] and page["COUNT"] == "0" and page["NEXT_FROMSEQ"] is None)
    owner.write("QGPL/JRNOTHER", {"KEY": "OTHER", "DATA": "never exposed"})
    owner.write("QGPL/JRNOBS", {"KEY": "A", "DATA": "private before image"})
    owner.write("QGPL/JRNOBS", {"DATA": "private after image"}, "RRN(1)")
    owner.sql("DELETE FROM qgpl.jrnobs WHERE rrn=1")
    entries, page = inspect(owner)
    baseline = entries["rows"]
    check("journal committed metadata contains INSERT UPDATE DELETE", [r[6] for r in baseline], ["INSERT", "UPDATE", "DELETE"])
    check("journal omits images and unrelated object events", len(baseline) == 3 and all(len(r) == 10 and r[2:5] == ["QGPL", "JRNOBS", "PF_MEMBER"] for r in baseline) and "private" not in str(entries) and "never exposed" not in str(entries))
    check("journal documents stored role without inventing Unix identity", entries["columns"][7] == "SQL_ACTOR_ROLE" and all(owner.info["job_id"] in r[7] for r in baseline))
    check("journal retains transactional record images internally", admin("SELECT count(*) FROM l400_catalog.journal j JOIN l400_catalog.objects o ON o.id=j.object_id WHERE o.name='JRNOBS' AND (before_image IS NOT NULL OR after_image IS NOT NULL)"), "3")
    check("journal timestamp and transaction ID are visible metadata", all(r[8].isdigit() and r[9].endswith("Z") for r in baseline))
    first, page = inspect(owner, "QGPL/JRNOBS", "MAXENT(1)")
    check("journal page states allocation ordering and no recovery watermark", page["ORDER"] == "ALLOCATION_SEQUENCE" and page["CONSISTENCY"] == "COMMITTED_SNAPSHOT_NOT_WATERMARK" and page["HAS_MORE"] == "YES" and first["rows"] == baseline[:1])
    remaining, page2 = inspect(owner, "QGPL/JRNOBS", f"FROMSEQ({page['NEXT_FROMSEQ']})")
    check("journal FROMSEQ is inclusive and bounded pagination returns remainder", remaining["rows"] == baseline[1:] and page2["HAS_MORE"] == "NO" and page2["NEXT_FROMSEQ"] is None)
    check("journal maximum FROMSEQ is accepted without wraparound", inspect(owner, "QGPL/JRNOBS", "FROMSEQ(9223372036854775807)")[0]["rows"], [])
    for option in ["FROMSEQ(0)", "FROMSEQ(-1)", "FROMSEQ(9223372036854775808)", "MAXENT(0)", "MAXENT(129)", "IMAGES(*YES)"]:
        owner.call("L400DSPJRN", "FILE(QGPL/JRNOBS)", option, succeeds=False)
    for file in ["QGPL/JRNLF", "QTEMP/JRNTEMP", "QGPL/NOSUCHPF"]:
        owner.call("L400DSPJRN", f"FILE({file})", succeeds=False)
    check("journal rejects invalid bounds unknown parameters LF QTEMP and absent files", True)
    owner.call("STRCMTCTL")
    owner.write("QGPL/JRNOBS", {"KEY": "ROLLEDBACK", "DATA": "pending"})
    rollback_sequence = int(admin("SELECT last_value FROM l400_catalog.journal_sequence_seq"))
    check("journal excludes own uncommitted event without ending commitment control", inspect(owner)[0]["rows"], baseline)
    owner.call("ROLLBACK")
    check("journal rollback removes event with its record", inspect(owner)[0]["rows"] == baseline and "ROLLEDBACK" not in owner.sql("SELECT * FROM qgpl.jrnobs"))

    # Distinct members avoid the transactional member RRN allocator lock.
    # The earlier allocation remains open while the later one really commits.
    for member in ["SLOW", "FAST"]:
        owner.call("ADDPFM", "FILE(QGPL/JRNOBS)", f"MBR({member})")
    slow, fast = connect(), connect()
    slow.call("STRCMTCTL")
    slow.write("QGPL/JRNOBS", {"KEY": "SLOW", "DATA": "late commit"}, "MBR(SLOW)")
    slow_sequence = int(admin("SELECT last_value FROM l400_catalog.journal_sequence_seq"))
    fast.write("QGPL/JRNOBS", {"KEY": "FAST", "DATA": "early commit"}, "MBR(FAST)")
    visible = inspect(owner)[0]["rows"]
    fast_sequence = int(visible[-1][0])
    check("journal observes later committed allocation while earlier transaction remains open", visible[:-1] == baseline and visible[-1][4] == "FAST" and fast_sequence > slow_sequence > rollback_sequence)
    slow.call("COMMIT")
    slow_role = disconnect_retaining_role(slow)
    fast_role = disconnect_retaining_role(fast)
    all_rows = inspect(owner)[0]["rows"]
    check("journal rescan includes late commit at earlier allocated sequence", [int(r[0]) for r in all_rows[-2:]], [slow_sequence, fast_sequence])
    check("journal forward allocation filter deliberately is not a commit watermark", inspect(owner, "QGPL/JRNOBS", f"FROMSEQ({fast_sequence + 1})")[0]["rows"], [])
    check("journal actors match both retained roles after their backends exit",
          [row[7] for row in all_rows[-2:]], [slow_role, fast_role])
    check("ordinary job SQL journal visibility remains restricted to its actor", owner.call("STRSQL", "SELECT count(*)::text FROM l400_catalog.journal", structured=True)["tables"][0]["rows"][0][0], "4")

    sequence, original_actor = all_rows[0][0], all_rows[0][7]
    try:
        admin(f"UPDATE l400_catalog.journal SET actor=repeat('x',1000000) WHERE sequence={sequence}")
        rejected = owner.call("L400DSPJRN", "FILE(QGPL/JRNOBS)", succeeds=False)
        check("journal corrupt oversized metadata fails instead of leaking or truncating",
              rejected["code"] == "CPF0001" and not rejected.get("tables")
              and rejected["message"] == "I/O operation failed: Invalid journal metadata text")
    finally:
        admin(f"UPDATE l400_catalog.journal SET actor='{original_actor}' WHERE sequence={sequence}")
    check("journal read-only observation preserves all committed rows", inspect(owner)[0]["rows"], all_rows)
    owner.call("CRTPF", "FILE(QGPL/JRNBOUND)")
    owner.sql("INSERT INTO qgpl.jrnbound(key,data) SELECT n::text,'bounded' FROM generate_series(1,130) n")
    bounded, page = inspect(owner, "QGPL/JRNBOUND")
    tail, last_page = inspect(owner, "QGPL/JRNBOUND", f"FROMSEQ({page['NEXT_FROMSEQ']})")
    check("journal enforces 128-entry default cap with complete finite remainder", len(bounded["rows"]) == 128 and page["HAS_MORE"] == "YES" and len(tail["rows"]) == 2 and last_page["HAS_MORE"] == "NO")
    return all_rows


def verify_reopened(session, rows, check):
    check("journal metadata survives runtime restart with original actor roles", inspect(session)[0]["rows"], rows)
    check("fresh job SQL does not inherit previous journal actor visibility", session.call("STRSQL", "SELECT count(*)::text FROM l400_catalog.journal", structured=True)["tables"][0]["rows"][0][0], "0")


def exercise_programs(session, check):
    """The command and both result tables cross the actual native ABI."""
    session.call("CRTSRCPF", "FILE(QGPL/JRNPROGS)")

    def quote(source):
        return "'" + source.replace("'", "''") + "'"

    def compile(name, kind, source):
        session.call("ADDPFM", "FILE(QGPL/JRNPROGS)", f"MBR({name})", f"SRCTYPE({kind})")
        revision = session.call("L400SRC", "OP(READ)", "FILE(QGPL/JRNPROGS)", f"MBR({name})", structured=True)["tables"][0]["rows"][0][1]
        session.call("L400SRC", "OP(WRITE)", "FILE(QGPL/JRNPROGS)", f"MBR({name})", f"CONTENT({quote(source)})", f"REVISION({revision})")
        session.call("CRTPGM" if kind == "C" else "CRTCLPGM", f"PGM(QGPL/{name})", "SRCFILE(QGPL/JRNPROGS)", f"SRCMBR({name})")

    compile("JRNC", "C", r'''
#include <stdint.h>
#include <string.h>
#include <stdio.h>
extern uint32_t l400_command_buffer(const unsigned char*,uint32_t);
extern uint32_t l400_result_field(uint32_t,uint32_t,uint32_t,unsigned char*,uint32_t,uint32_t*);
int main(void) {
 const char *request="L400DSPJRN FILE(QGPL/JRNOBS) MAXENT(1)";
 if(l400_command_buffer((const unsigned char*)request,strlen(request))) return 1;
 unsigned char value[128]; uint32_t length=0;
 if(l400_result_field(0,0,6,value,sizeof(value),&length) || length!=6 || memcmp(value,"INSERT",6)) return 2;
 const char *consistency="COMMITTED_SNAPSHOT_NOT_WATERMARK";
 if(l400_result_field(1,0,6,value,sizeof(value),&length) || length!=strlen(consistency) || memcmp(value,consistency,length)) return 3;
 puts("C-JOURNAL-METADATA-OK"); return 0;
}
''')
    compile("JRNCL", "CLP", "PGM\nL400DSPJRN FILE(QGPL/JRNOBS) MAXENT(1)\nSNDPGMMSG MSG('CL-JOURNAL-METADATA-OK')\nENDPGM\n")
    check("journal C native CALL receives event and pagination tables through ABI", "C-JOURNAL-METADATA-OK" in session.call("CALL", "PGM(QGPL/JRNC)")["message"])
    check("journal CL native CALL dispatches shared command without SQL fallback", "CL-JOURNAL-METADATA-OK" in session.call("CALL", "PGM(QGPL/JRNCL)")["message"])


def after_reduction(peer, factory, probe, label, check):
    """Observe the terminated backend, then check policy on a new same-UID job."""
    ended = probe(peer)
    check(f"{label} terminates the original PostgreSQL connection",
          ended["code"] == "CPF0001" and "SQLSTATE(57P01)" in ended["message"]
          and not ended.get("tables"))
    peer.close()
    peer = factory(65534)
    denied = probe(peer)
    check(f"{label} denies the same request on a fresh job",
          denied["code"] == "CPF0001" and "authority insufficient" in denied["message"].lower()
          and not denied.get("tables") and ended["session"]["uid"] == denied["session"]["uid"] == 65534
          and ended["session"]["job_id"] != denied["session"]["job_id"])
    return peer


def journal_denial(peer):
    return peer.call("L400DSPJRN", "FILE(QGPL/JRNACL)", succeeds=False)


def exercise_authorities(owner, factory, check):
    """Real different UID; *USE/*CHANGE never expose cross-job history."""
    owner.call("CRTPF", "FILE(QGPL/JRNACL)")
    owner.write("QGPL/JRNACL", {"KEY": "OWNER", "DATA": "private owner image"})
    owner.call("GRTOBJAUT", "OBJ(QGPL/JRNACL)", "OBJTYPE(*FILE)", "USER(*PUBLIC)", "AUT(*USE)")
    peer = factory(65534)

    def grant(level):
        owner.call("GRTOBJAUT", "OBJ(QGPL/JRNACL)", "OBJTYPE(*FILE)", "USER(NOBODY)", f"AUT({level})")

    def denied():
        response = journal_denial(peer)
        assert "authority insufficient" in response["message"].lower(), response

    peer.call("DSPPFM", "FILE(QGPL/JRNACL)")
    denied()
    check("journal cross-UID PUBLIC USE reads file but cannot inspect history", True)
    grant("*CHANGE")
    peer.write("QGPL/JRNACL", {"KEY": "PEER", "DATA": "private peer image"})
    denied()
    check("journal cross-UID CHANGE writes record but cannot inspect history", True)
    grant("*ALL")
    rows = inspect(peer, "QGPL/JRNACL")[0]["rows"]
    check("journal cross-UID ALL sees both exact stored actor roles without images", len(rows) == 2 and owner.info["job_id"] in rows[0][7] and peer.info["job_id"] in rows[1][7] and "private" not in str(rows))
    for level in ["*USE", "*EXCLUDE"]:
        grant(level)
        peer = after_reduction(peer, factory, journal_denial, f"journal reduction to {level}", check)
    owner.call("RVKOBJAUT", "OBJ(QGPL/JRNACL)", "OBJTYPE(*FILE)", "USER(NOBODY)", "AUT(*ALL)")
    denied()
    check("revoking explicit EXCLUDE still leaves only PUBLIC USE", True)
    # Authority reductions deliberately terminate that job's SQL backend. A new
    # job must still inherit PUBLIC USE; observation never revives a killed one.
    inherited = factory(65534)
    inherited.call("DSPPFM", "FILE(QGPL/JRNACL)")
    inherited.call("L400DSPJRN", "FILE(QGPL/JRNACL)", succeeds=False)
    check("journal revocation preserves PUBLIC data reads only in a fresh SQL job", True)
    inherited.close()
    grant("*ALL")
    peer.close()
    return rows


def verify_authorities_reopened(owner, factory, rows, check):
    peer = factory(65534)
    check("journal cross-UID ALL and original actor metadata survive restart", inspect(peer, "QGPL/JRNACL")[0]["rows"], rows)
    owner.call("RVKOBJAUT", "OBJ(QGPL/JRNACL)", "OBJTYPE(*FILE)", "USER(NOBODY)", "AUT(*ALL)")
    peer = after_reduction(peer, factory, journal_denial, "journal revocation after restart", check)
    peer.close()
