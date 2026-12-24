"""Cross-UID data authority checks, called by test_runtime_database.py."""
import json
import select
import subprocess
import uuid
from runtime_binary_fixture import stage_executables

IMAGE = "ubuntu@sha256:3595d7fc4286a33fad0fd853a4063e654287a9c3787437d7937c94ca3f7a804e"


class UnavailablePeerIdentity(RuntimeError):
    """A requested kernel UID is not representable at the service boundary."""
    def __init__(self, expected, observed):
        self.expected, self.observed = expected, observed
        super().__init__(f"Kernel peer UID {expected} unavailable: service observes {observed}")


def exercise(owner, socket, binaries, admin, check, restarted=False, blocked=None):
    name = "linux400-authority-" + uuid.uuid4().hex
    created = False
    clients = []
    mode = socket.stat().st_mode & 0o777
    fixture_owner, staged = stage_executables([binaries / "l400-session"])

    def run(*args):
        return subprocess.run(args, text=True, capture_output=True, check=True, timeout=30)

    class Peer:
        def __init__(self, uid=65534):
            self.child = subprocess.Popen(["docker", "exec", "-i", "--user", f"{uid}:{uid}",
                name, "/opt/l400-session", "--socket", "/runtime.sock", "--json"],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                text=True, bufsize=1)
            clients.append(self)
            response = self.receive()
            assert response["code"] == "CPF0000", response
            observed = response["session"]["uid"]
            if observed != uid:
                self.close()
                raise UnavailablePeerIdentity(uid, observed)

        def receive(self):
            if not select.select([self.child.stdout], [], [], 40)[0]:
                raise TimeoutError("Authority client response")
            line = self.child.stdout.readline()
            if not line:
                raise RuntimeError(self.child.stderr.read())
            return json.loads(line)

        def call(self, source, succeeds=True):
            self.child.stdin.write(source + "\n")
            self.child.stdin.flush()
            response = self.receive()
            assert (response["code"] == "CPF0000") == succeeds, (source, response)
            return response["message"]

        def close(self):
            if self.child.poll() is None:
                self.child.stdin.close()
                self.child.stdin = None
                self.child.communicate(timeout=10)

    try:
        # Mount the socket inode, never the private root or database socket.
        # The containing host directory remains private to the test runner.
        socket.chmod(0o666)
        run("docker", "create", "--name", name, "--network", "none", "--pid", "host",
            "--label", "linux400.purpose=runtime-authority-test",
            "--mount", f"type=bind,source={socket},target=/runtime.sock,readonly",
            "--mount", f"type=bind,source={staged['l400-session']},target=/opt/l400-session,readonly",
            IMAGE, "sleep", "600")
        created = True
        run("docker", "start", name)
        exercise_authorities(owner, Peer, admin, check, restarted=restarted, blocked=blocked)
    finally:
        for peer in clients:
            peer.close()
        if created:
            run("docker", "rm", "-f", name)
        socket.chmod(mode)
        fixture_owner.cleanup()


def exercise_authorities(owner, peer_factory, admin, check, restarted=False, blocked=None):
    """Run the same authority contract in a caller-owned kernel identity domain.

    The factory must authenticate and strictly verify each requested kernel UID.
    Its caller owns peer lifetimes and fixture cleanup. No identity is substituted.
    """
    def grant(subject, authority, file="QGPL/SHARED"):
        owner.call("GRTOBJAUT", f"OBJ({file})", "OBJTYPE(*FILE)", subject, f"AUT({authority})")

    def revoke(subject):
        owner.call("RVKOBJAUT", "OBJ(QGPL/SHARED)", "OBJTYPE(*FILE)", subject, "AUT(*ALL)")

    if restarted:
        peer = peer_factory()
        check("restarted service reconstructs cross-UID SQL and record grants", "committed" in peer.call("DSPPFM FILE(QGPL/SHARED)") and "committed" in peer.call("STRSQL SELECT * FROM qgpl.shared"))
        peer.call("WRTPFM FILE(QGPL/SHARED) KEY(RESTART) DATA(denied)", False)
        peer.call("STRSQL DELETE FROM qgpl.shared", False)
        check("typed filesystem group authority survives restart", "GROUPQUEUE" in peer.call("DSPOBJD OBJ(QGPL/GROUPQUEUE) OBJTYPE(*DTAQ)"))
        peer.call("SNDDTAQ DTAQ(QGPL/GROUPQUEUE) MSG(denied)",False)
        return
    owner.call("CRTPF", "FILE(QGPL/SHARED)")
    owner.write("QGPL/SHARED", {"KEY": "A", "DATA": "committed"})
    owner.call("CRTLF", "FILE(QGPL/SHAREDLF)", "SRCFILE(QGPL/SHARED)", "KEY(KEY)")
    peer = peer_factory()
    peer.call("CRTLIB LIB(PRIVATEUSER)",False)
    owner.call("GRTOBJAUT","OBJ(QSYS/QSYS)","OBJTYPE(*LIB)","USER(NOBODY)","AUT(*ALL)")
    peer.call("CRTLIB LIB(PRIVATEUSER) TEXT('Peer-owned library')")
    owner.call("RVKOBJAUT","OBJ(QSYS/QSYS)","OBJTYPE(*LIB)","USER(NOBODY)","AUT(*ALL)")
    peer.call("CRTDTAQ DTAQ(PRIVATEUSER/QUEUE)")
    check("library creation uses authenticated owner and namespace authority", "NOBODY" in peer.call("DSPOBJD OBJ(QSYS/PRIVATEUSER) OBJTYPE(*LIB)"))
    owner_profile=owner.info["profile"]
    owner.call("SNDDTAQ","DTAQ(PRIVATEUSER/QUEUE)","MSG(denied)",succeeds=False)
    peer.call(f"GRTOBJAUT OBJ(PRIVATEUSER/QUEUE) OBJTYPE(*DTAQ) USER({owner_profile}) AUT(*CHANGE)")
    owner.call("SNDDTAQ","DTAQ(PRIVATEUSER/QUEUE)","MSG(shared)")
    check("filesystem authority grants take effect across UIDs", "shared" in peer.call("RCVDTAQ DTAQ(PRIVATEUSER/QUEUE) WAIT(0)"))
    peer.call(f"GRTOBJAUT OBJ(PRIVATEUSER/QUEUE) OBJTYPE(*DTAQ) USER({owner_profile}) AUT(*EXCLUDE)")
    owner.call("DSPDTAQ","DTAQ(PRIVATEUSER/QUEUE)",succeeds=False)
    peer.call(f"RVKOBJAUT OBJ(PRIVATEUSER/QUEUE) OBJTYPE(*DTAQ) USER({owner_profile}) AUT(*ALL)")
    owner.call("DSPDTAQ","DTAQ(PRIVATEUSER/QUEUE)")
    owner.call("SNDDTAQ","DTAQ(PRIVATEUSER/QUEUE)","MSG(denied)",succeeds=False)
    check("filesystem private exclusion overrides public and revoke restores inheritance",True)
    peer.call(f"CHKOBJAUT OBJ(PRIVATEUSER/QUEUE) OBJTYPE(*DTAQ) USER({owner_profile}) AUT(*USE)")
    owner.call("CRTDTAQ","DTAQ(QGPL/SHARED)",succeeds=False)
    check("filesystem creation cannot hide a PostgreSQL file",True)
    owner.call("CRTDTAQ","DTAQ(QGPL/GROUPQUEUE)")
    owner.call("GRTOBJAUT","OBJ(QGPL/GROUPQUEUE)","OBJTYPE(*DTAQ)","USER(*PUBLIC)","AUT(*EXCLUDE)")
    peer.call("DSPDTAQ DTAQ(QGPL/GROUPQUEUE)",False)
    def queue_grant(subject,level):
        owner.call("GRTOBJAUT","OBJ(QGPL/GROUPQUEUE)","OBJTYPE(*DTAQ)",subject,f"AUT({level})")
    def queue_revoke(subject):
        owner.call("RVKOBJAUT","OBJ(QGPL/GROUPQUEUE)","OBJTYPE(*DTAQ)",subject,"AUT(*ALL)")
    queue_grant("GROUP(NOGROUP)","*CHANGE")
    peer.call("SNDDTAQ DTAQ(QGPL/GROUPQUEUE) MSG(group-granted)")
    check("filesystem group grant enables native operations in existing job", "group-granted" in owner.call("RCVDTAQ","DTAQ(QGPL/GROUPQUEUE)","WAIT(0)")["message"])
    owner.call("CHKOBJAUT","OBJ(QGPL/GROUPQUEUE)","OBJTYPE(*DTAQ)","USER(NOBODY)","AUT(*CHANGE)")
    queue_grant("USER(NOBODY)","*EXCLUDE")
    peer.call("DSPDTAQ DTAQ(QGPL/GROUPQUEUE)",False)
    queue_revoke("USER(NOBODY)")
    peer.call("DSPDTAQ DTAQ(QGPL/GROUPQUEUE)")
    check("private user exclusion overrides typed group and revoke restores it",True)
    queue_grant("USER(*PUBLIC)","*USE")
    queue_grant("GROUP(NOGROUP)","*EXCLUDE")
    peer.call("DSPDTAQ DTAQ(QGPL/GROUPQUEUE)",False)
    queue_grant("USER(NOBODY)","*USE")
    peer.call("DSPDTAQ DTAQ(QGPL/GROUPQUEUE)")
    check("typed group exclusion overrides public while private USE takes precedence",True)
    queue_revoke("USER(NOBODY)")
    queue_revoke("GROUP(*GID:65534)")
    peer.call("DSPDTAQ DTAQ(QGPL/GROUPQUEUE)")
    queue_grant("USER(*PUBLIC)","*EXCLUDE")
    peer.call("DSPDTAQ DTAQ(QGPL/GROUPQUEUE)",False)
    queue_grant("GROUP(NOGROUP)","*USE")
    rows=owner.call("DSPOBJAUT","OBJ(QGPL/GROUPQUEUE)","OBJTYPE(*DTAQ)",structured=True)["tables"][0]["rows"]
    check("authority display distinguishes group identity from user identity",any(row[:3]==["GROUP","65534","NOGROUP"] for row in rows))
    owner.call("GRTOBJAUT","OBJ(QGPL/GROUPQUEUE)","OBJTYPE(*DTAQ)","GROUP(NO_SUCH_GROUP)","AUT(*ALL)",succeeds=False)
    owner.call("GRTOBJAUT","OBJ(QGPL/GROUPQUEUE)","OBJTYPE(*DTAQ)","GROUP(NOGROUP)","USER(NOBODY)","AUT(*ALL)",succeeds=False)
    peer.call("GRTOBJAUT OBJ(QGPL/GROUPQUEUE) OBJTYPE(*DTAQ) GROUP(NOGROUP) AUT(*ALL)",False)
    owner.call("GRTOBJAUT","OBJ(QGPL/GROUPQUEUE)","OBJTYPE(*DTAQ)","GROUP(*GID:65534)","AUT(*ALL)",succeeds=False)
    check("group grant rejects unknown ambiguous and unauthorized requests",True)

    owner.call("CRTSRCPF", "FILE(QGPL/SRCAUTH)")
    created=owner.call("ADDPFM", "FILE(QGPL/SRCAUTH)", "MBR(PRIVATE)", "SRCTYPE(PF)", structured=True)
    revision=created["tables"][0]["rows"][0][1]
    peer.call("WRKMBRPDM FILE(QGPL/SRCAUTH)",False)
    peer.call("L400SRC OP(READ) FILE(QGPL/SRCAUTH) MBR(PRIVATE)",False)
    peer.call("CRTSRCPF FILE(PRIVATEUSER/SOURCES)")
    peer.call("CPYSRCF FROMFILE(QGPL/SRCAUTH) FROMMBR(PRIVATE) TOFILE(PRIVATEUSER/SOURCES)",False)
    grant("USER(NOBODY)","*USE",file="QGPL/SRCAUTH")
    check("source USE authority allows reading but not writing", "PRIVATE" in peer.call("WRKMBRPDM FILE(QGPL/SRCAUTH)"))
    peer.call(f"L400SRC OP(WRITE) FILE(QGPL/SRCAUTH) MBR(PRIVATE) CONTENT(denied) REVISION({revision})",False)
    peer.call("ADDPFM FILE(QGPL/SRCAUTH) MBR(DENIED)",False)
    peer.call("CPYSRCF FROMFILE(QGPL/SRCAUTH) FROMMBR(PRIVATE) TOFILE(PRIVATEUSER/SOURCES)")
    peer.call("CPYSRCF FROMFILE(PRIVATEUSER/SOURCES) FROMMBR(PRIVATE) TOFILE(QGPL/SRCAUTH) TOMBR(DENIED)",False)
    peer.call("CHGPFM FILE(QGPL/SRCAUTH) MBR(PRIVATE) TEXT(denied)",False)
    peer.call("RMVM FILE(QGPL/SRCAUTH) MBR(PRIVATE)",False)
    check("member copy requires source USE and destination CHANGE", "PRIVATE" in peer.call("WRKMBRPDM FILE(PRIVATEUSER/SOURCES)"))
    grant("USER(NOBODY)","*CHANGE",file="QGPL/SRCAUTH")
    peer.call(f"L400SRC OP(WRITE) FILE(QGPL/SRCAUTH) MBR(PRIVATE) CONTENT('peer source') REVISION({revision})")
    check("source CHANGE authority permits versioned save across UIDs",
          owner.call("L400SRC", "OP(READ)", "FILE(QGPL/SRCAUTH)", "MBR(PRIVATE)", structured=True)["tables"][0]["rows"][0][0],"peer source")
    peer.call("CHGPFM FILE(QGPL/SRCAUTH) MBR(PRIVATE) TEXT('Changed by peer') SRCTYPE(*NONE)")
    peer.call("RMVM FILE(QGPL/SRCAUTH) MBR(PRIVATE)",False)
    peer.call("CPYSRCF FROMFILE(PRIVATEUSER/SOURCES) FROMMBR(PRIVATE) TOFILE(QGPL/SRCAUTH) TOMBR(REMOVE)")
    grant("USER(NOBODY)","*ALL",file="QGPL/SRCAUTH")
    peer.call("RMVM FILE(QGPL/SRCAUTH) MBR(REMOVE)")
    check("member metadata requires CHANGE and removal requires ALL", "PRIVATE" in peer.call("WRKMBRPDM FILE(QGPL/SRCAUTH)"))
    owner.call("RVKOBJAUT", "OBJ(QGPL/SRCAUTH)", "OBJTYPE(*FILE)", "USER(NOBODY)", "AUT(*ALL)")
    peer.call("L400SRC OP(READ) FILE(QGPL/SRCAUTH) MBR(PRIVATE)",False)
    check("source authority revocation applies to an existing session",True)

    # A denied operation on a healthy job must not look like a lost backend.
    for command in ["DSPPFM", "DSPFFD", "DSPFD", "DSPDBR"]:
        denial = peer.call(f"{command} FILE(QGPL/SHARED)", False)
        check(f"{command} denies missing USE before executing the operation",
              "SQLSTATE 42501 (Session/NotSent)" in denial)
    denial = peer.call("STRSQL SELECT * FROM qgpl.shared", False)
    check("the PostgreSQL backend denies unauthorized SELECT",
          "SQLSTATE 42501 (Backend/ServerReported)" in denial)
    peer.call("DSPOBJD OBJ(QGPL/SHARED)",False)
    peer.call("CHKOBJINT OBJ(QGPL/SHARED)",False)
    check("catalog hides files without USE authority", "SHARED" not in peer.call("WRKOBJ OBJ(QGPL/SHAR*)"))
    check("new files deny other UIDs in SQL and record access", True)
    grant("USER(NOBODY)", "*USE")
    check("DSPFFD enforces authenticated object authority", "CHAR" in peer.call("DSPFFD FILE(QGPL/SHARED)"))
    check("DSPFD allows USE while DSPDBR hides unauthorized logical files",
          "PF_MEMBER" in peer.call("DSPFD FILE(QGPL/SHARED)") and "SHAREDLF" not in peer.call("DSPDBR FILE(QGPL/SHARED)"))
    peer.call("OVRDBF FILE(OVRALIAS) TOFILE(QGPL/SHARED) OVRSCOPE(*JOB)")
    peer.call("L400RCD OP(OPEN) ID(OVRAUTH) FILE(OVRALIAS)")
    peer.call("L400RCD OP(READ) ID(OVRAUTH)")
    peer.call("L400RCD OP(OPEN) ID(OVRWRITE) FILE(OVRALIAS) MODE(*UPDATE)", False)
    peer.call("L400RCD OP(CLOSE) ID(OVRAUTH)")
    check("override target enforces USE versus CHANGE across UIDs", True)
    peer.call("L400RCD OP(OPEN) ID(PROTECTED) FILE(QGPL/SHARED)")
    peer.call("L400RCD OP(READ) ID(PROTECTED)")
    peer.call("L400RCD OP(SETLL) ID(PROTECTED) KEYS(*END)")
    peer.call("L400RCD OP(READP) ID(PROTECTED)")
    peer.call("L400RCD OP(CHAIN) ID(PROTECTED) RRN(1)")
    peer.call("L400RCD OP(OPEN) ID(DENIED) FILE(QGPL/SHARED) MODE(*UPDATE)", False)
    check("record cursors enforce USE versus CHANGE across UIDs", True)
    check("USE authority permits integrity verification", "Logical integrity verified" in peer.call("CHKOBJINT OBJ(QGPL/SHARED)"))
    peer.call("CPYOBJ OBJ(QGPL/SHARED) TOOBJ(PRIVATEUSER/COPIED)")
    check("USE copy belongs to caller and retains readable data", "committed" in peer.call("STRSQL SELECT * FROM privateuser.copied") and admin("SELECT owner_uid FROM l400_catalog.objects WHERE library='PRIVATEUSER' AND name='COPIED'")=="65534")
    owner.call("DSPPFM","FILE(PRIVATEUSER/COPIED)",succeeds=False)
    check("copy does not inherit source private authorities",admin("SELECT count(*) FROM l400_catalog.authorities a JOIN l400_catalog.objects o ON o.id=a.object_id WHERE o.library='PRIVATEUSER' AND o.name='COPIED'"),"0")
    peer.call("CPYOBJ OBJ(QGPL/SHARED) TOOBJ(QGPL/DENIEDCOPY)",False)
    check("live USE grant enables SQL and native reads", "committed" in peer.call("STRSQL SELECT * FROM qgpl.shared") and "committed" in peer.call("DSPPFM FILE(QGPL/SHARED)"))
    peer.call("WRTPFM FILE(QGPL/SHARED) KEY(B) DATA(denied)", False)
    peer.call("STRSQL INSERT INTO qgpl.shared(key,data) VALUES('B','denied')", False)
    peer.call("ADDPFM FILE(QGPL/SHARED) MBR(DENIED)", False)
    peer.call("GRTOBJAUT OBJ(QGPL/SHARED) OBJTYPE(*FILE) USER(*PUBLIC) AUT(*ALL)", False)
    peer.call("CHGOBJD OBJ(QGPL/SHARED) TEXT(denied)",False)
    peer.call("RNMOBJ OBJ(QGPL/SHARED) NEWNAME(DENIED)",False)
    peer.call("DLTOBJ OBJ(QGPL/SHARED) CONFIRM(*YES)",False)
    check("USE can inspect catalog but cannot change objects", "SHARED" in peer.call("DSPOBJD OBJ(QGPL/SHARED)"))
    check("USE cannot write or administer file authorities", True)
    grant("USER(NOBODY)", "*USE", "QGPL/SHAREDLF")
    check("DSPDBR shows a dependent after its live USE grant",
          "SHAREDLF" in peer.call("DSPDBR FILE(QGPL/SHARED)") and "PF_MEMBER" in peer.call("DSPFD FILE(QGPL/SHAREDLF)"))
    check("LF grants allow both access paths with base authority", "committed" in peer.call("DSPPFM FILE(QGPL/SHAREDLF)") and "committed" in peer.call("STRSQL SELECT * FROM qgpl.sharedlf"))
    grant("USER(NOBODY)", "*CHANGE")
    peer.call("WRTPFM FILE(QGPL/SHARED) KEY(B) DATA(native)")
    peer.call("STRSQL INSERT INTO qgpl.shared(key,data) VALUES('C','sql')")
    peer.call("CLRPFM FILE(QGPL/SHARED)", False)
    peer.call("ADDPFM FILE(QGPL/SHARED) MBR(DENIED)", False)
    peer.call("STRSQL UPDATE l400_catalog.authorities SET authority=3", False)
    peer.call("STRSQL SET ROLE postgres", False)
    database_id = admin("SELECT oid FROM pg_database WHERE datname=current_database()")
    peer.call(f"STRSQL SET ROLE l400_{database_id}_u_65534", False)
    peer.call("STRSQL UPDATE l400_catalog.authority_audit SET actor_uid=0", False)
    check("CHANGE permits record DML but denies management and catalog edits", True)
    peer.call("STRCMTCTL")
    peer.call("STRSQL DECLARE protected_cursor CURSOR FOR SELECT * FROM qgpl.shared")
    peer.call("STRSQL UPDATE qgpl.shared SET data='uncommitted'")
    grant("USER(NOBODY)", "*USE")
    # Reducing the grant terminates the backend and invalidates its activation.
    # No other job may continue this cursor, transaction or pending write.
    fetch = peer.call("STRSQL FETCH ALL FROM protected_cursor", False)
    position = peer.call("L400RCD OP(SETLL) ID(PROTECTED) KEYS('[]')", False)
    read = peer.call("L400RCD OP(READ) ID(PROTECTED)", False)
    peer.call("COMMIT", False)
    check("reduced authority closes the data job and rejects further positioning and reads",
          "SQLSTATE 08003 (Session/NotSent)" in fetch
          and all("Activation unusable" in message for message in [position, read]))
    check("authority reduction closes cursors and rolls back pending writes", "uncommitted" not in owner.sql("SELECT * FROM qgpl.shared") and admin("SELECT count(*) FROM l400_catalog.journal WHERE after_image->>'data'='uncommitted'") == "0")
    # Verify the retained *USE grant with a fresh cursor only after proving closure.
    peer.close()
    peer = peer_factory()
    peer.call("OVRDBF FILE(OVRALIAS) TOFILE(QGPL/SHARED) OVRSCOPE(*JOB)")
    peer.call("L400RCD OP(OPEN) ID(PROTECTED) FILE(QGPL/SHARED)")
    peer.call("L400RCD OP(SETLL) ID(PROTECTED) KEYS('[]')")
    check("a new USE job can position and read the committed record",
          "Record status 00" in peer.call("L400RCD OP(READ) ID(PROTECTED)")
          and "committed" in peer.call("DSPPFM FILE(QGPL/SHARED)"))
    grant("USER(NOBODY)", "*EXCLUDE")
    peer.call("L400RCD OP(READP) ID(PROTECTED)", False)
    peer.call("L400RCD OP(CHAIN) ID(PROTECTED) RRN(1)", False)
    check("live exclusion denies reverse and RRN reads on an existing cursor", True)
    peer.call("L400RCD OP(OPEN) ID(OVRAUTH) FILE(OVRALIAS)", False)
    excluded = peer_factory()
    excluded.call("OVRDBF FILE(OVRALIAS) TOFILE(QGPL/SHARED) OVRSCOPE(*JOB)")
    denial = excluded.call("L400RCD OP(OPEN) ID(OVRAUTH) FILE(OVRALIAS)", False)
    check("exclusion denies the override target on a fresh job too",
          "SQLSTATE 42501 (Session/NotSent)" in denial)
    excluded.close()
    grant("USER(NOBODY)", "*USE")
    peer.close()
    peer = peer_factory()
    check("new job retains reduced read authority", "committed" in peer.call("DSPPFM FILE(QGPL/SHARED)"))
    grant("GROUP(NOGROUP)", "*CHANGE")
    peer.call("WRTPFM FILE(QGPL/SHARED) KEY(D) DATA(denied)", False)
    revoke("USER(NOBODY)")
    peer.call("WRTPFM FILE(QGPL/SHARED) KEY(D) DATA(group)")
    check("private authority overrides groups and revoke restores group access", True)
    grant("USER(*PUBLIC)", "*USE")
    try:
        public = peer_factory(1)
    except UnavailablePeerIdentity as error:
        if blocked is None:
            raise
        blocked("PUBLIC authority with a third distinct kernel UID",
                str(error), expected_uid=error.expected, observed_uid=error.observed)
        public = None
    if public is not None:
        check("PUBLIC authority grants a different UID access", "group" in public.call("DSPPFM FILE(QGPL/SHARED)"))
    grant("USER(NOBODY)", "*EXCLUDE")
    peer.close()
    peer = peer_factory()
    peer.call("DSPPFM FILE(QGPL/SHARED)", False)
    peer.call("DSPFFD FILE(QGPL/SHARED)", False)
    peer.call("STRSQL SELECT * FROM qgpl.shared", False)
    peer.call("STRSQL SELECT * FROM qgpl.sharedlf", False)
    peer.call("DSPPFM FILE(QGPL/SHAREDLF)", False)
    peer.call("DSPFD FILE(QGPL/SHAREDLF)", False)
    peer.call("DSPDBR FILE(QGPL/SHAREDLF)", False)
    check("logical file descriptions require base authority after revocation", True)
    peer.call("CPYOBJ OBJ(QGPL/SHAREDLF) TOOBJ(PRIVATEUSER/DENIEDLF)",False)
    check("explicit EXCLUDE overrides PUBLIC and groups including LF base reads", True)
    if public is not None:
        public.call("DSPPFM FILE(QGPL/SHARED)")
    owner.call("CHKOBJAUT", "OBJ(QGPL/SHARED)", "OBJTYPE(*FILE)", "USER(NOBODY)", "AUT(*USE)", succeeds=False)
    owner.call("CHKOBJAUT", "OBJ(QGPL/SHARED)", "OBJTYPE(*FILE)", "USER(DAEMON)", "AUT(*USE)")
    display = owner.call("DSPOBJAUT", "OBJ(QGPL/SHARED)", "OBJTYPE(*FILE)", structured=True)
    check("authority display exposes structured persisted entries", any("*EXCLUDE" in row for row in display["tables"][0]["rows"]))
    grant("USER(NOBODY)", "*ALL")
    peer.call("ADDPFM FILE(QGPL/SHARED) MBR(OTHER)")
    peer.call("GRTOBJAUT OBJ(QGPL/SHARED) OBJTYPE(*FILE) USER(DAEMON) AUT(*CHANGE)")
    check("ALL enables member and authority administration", True)
    peer.call("STRSQL GRANT SELECT ON qgpl.shared TO PUBLIC")
    check("ALL does not grant PostgreSQL delegation privileges", admin("SELECT count(*) FROM pg_class c CROSS JOIN LATERAL aclexplode(c.relacl) a WHERE c.oid='qgpl.shared'::regclass AND a.grantee=0"), "0")
    peer.call("STRCMTCTL")
    peer.call("GRTOBJAUT OBJ(QGPL/SHARED) OBJTYPE(*FILE) USER(DAEMON) AUT(*USE)", False)
    peer.call("ROLLBACK")
    peer.call("RVKOBJAUT OBJ(QGPL/SHARED) OBJTYPE(*FILE) USER(DAEMON) AUT(*USE)", False)
    peer.call("CRTPF FILE(QTEMP/PRIVATE)")
    peer.call("GRTOBJAUT OBJ(QTEMP/PRIVATE) OBJTYPE(*FILE) USER(*PUBLIC) AUT(*USE)", False)
    check("authority changes reject transactions, unsupported revoke and QTEMP sharing", True)
    grant("USER(NOBODY)", "*USE")
    peer.close()
    revoke("GROUP(NOGROUP)")
    revoke("USER(*PUBLIC)")
    revoke("USER(DAEMON)")
    check("authority audit retains grant revoke and authenticated actor",
          int(admin("SELECT count(*) FROM l400_catalog.authority_audit WHERE actor_uid=65534 AND kind='USER' AND subject_id=1")) == 1
          and int(admin("SELECT count(*) FROM l400_catalog.authority_audit WHERE after_authority IS NULL")) >= 4)
