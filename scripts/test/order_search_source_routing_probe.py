"""Narrow SRC/PF routing qualification on a new private PostgreSQL fixture."""
import os

from test_runtime_database import Session


def verify_source_routing(endpoint, root, check):
    catalog = Session(endpoint)
    data = Session(endpoint)
    try:
        src = "FILE(QGPL/RTSRC)"
        # Use the same basename for both file kinds in different libraries.
        catalog.call("CRTLIB", "LIB(RTDATA)")
        pf = "FILE(RTDATA/RTSRC)"
        catalog.call("CRTSRCPF", src)
        catalog.call("ADDPFM", src, "MBR(FRESH)", "SRCTYPE(C)")
        # Only perturb the command definition in the temporary fixture root.
        cmd = root / "QSYS/ADDPFM"
        attr = "user.l400.cmd.schema"
        schema = os.getxattr(cmd, attr)
        try:
            os.setxattr(cmd, attr, b"0")
            denied = catalog.call("ADDPFM", src, "MBR(STALE)", succeeds=False)
            check("configured runtime still checks the catalog source command definition",
                  "Command definition differs" in denied["message"])
        finally:
            os.setxattr(cmd, attr, schema)
        attributes = {name: os.getxattr(cmd, name) for name in os.listxattr(cmd)}
        try:
            catalog.call("GRTOBJAUT", "OBJ(QSYS/ADDPFM)", "OBJTYPE(*CMD)",
                         "USER(*PUBLIC)", "AUT(*EXCLUDE)")
            os.setxattr(cmd, "user.l400.owner", b"SYNTHETICOWNER")
            os.setxattr(cmd, "user.l400.owner_uid", b"4294967294")
            denied = catalog.call("ADDPFM", src, "MBR(DENIED)", succeeds=False)
            check("configured runtime still requires USE on the SRC command",
                  "unauthorized" in denied["message"])
        finally:
            for name in set(os.listxattr(cmd)) - attributes.keys():
                os.removexattr(cmd, name)
            for name, value in attributes.items():
                os.setxattr(cmd, name, value)

        # Database ADDPFM retains its route on a SQL-bound job.
        data.call("STRSQL", "SELECT 1")
        data.call("CRTPF", pf, "FIELDS(ID:INT)", "KEY(ID)")
        data.call("ADDPFM", "FILE(RTSRC)", "LIB(RTDATA)", "MBR(SECOND)")
        check("database ADDPFM still uses the bound PostgreSQL job",
              ["SECOND", "*NO", "0", "0"] in data.call(
                  "DSPFD", pf, "TYPE(*MBR)", structured=True)["tables"][0]["rows"])

        data.call("STRCMTCTL")
        active = data.call("ADDPFM", src, "MBR(ACTIVE)", succeeds=False)
        check("bound SQL job rejects SRC ADDPFM before publication",
              "other publication paths are not integrated" in active["message"])
        data.call("ROLLBACK")
        idle = data.call("ADDPFM", src, "MBR(IDLE)", succeeds=False)
        check("rollback retains the bound job's SRC publication restriction",
              "other publication paths are not integrated" in idle["message"])
        rows = catalog.call("WRKMBRPDM", src, structured=True)["tables"][0]["rows"]
        check("only unbound SRC ADDPFM published a member, with its source type",
              [row[:2] for row in rows] == [["FRESH", "C"]])
    finally:
        data.close()
        catalog.close()
