"""Actual distinct peers revoke a live FIFO wait, without holding catalog open."""
import select
import time


def exercise_authorities(administrator, sender, operator, command, verify, response):
    queue = "QGPL/WAITAUTH"
    command(administrator, f"CRTDTAQ DTAQ({queue})")
    command(administrator, f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(*PUBLIC) AUT(*EXCLUDE)")
    command(administrator, f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*CHANGE)")
    command(administrator, f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(NOBODY) AUT(*USE)")
    wait = f"RCVDTAQ DTAQ({queue}) RCVFMT(*HEX) MAXLEN(16) WAIT(2)"
    command(operator, wait, False)
    sender.stdin.write(wait + "\n")
    sender.stdin.flush()
    verify("binary FIFO wait remains pending while queue is empty", not select.select([sender.stdout], [], [], 0.1)[0])
    started = time.monotonic()
    command(administrator, f"RVKOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*ALL)")
    denied = response(sender)
    verify("binary FIFO releases catalog while waiting and current revocation aborts before timeout", denied["code"] in ["CPF2204", "CPF3202"] and time.monotonic() - started < 1.5 and denied["session"]["uid"] == 1001)
    command(administrator, f"SNDDTAQ DTAQ({queue}) DATAHEX(00ff80)")
    displayed = command(operator, f"DSPDTAQ DTAQ({queue})")["tables"]
    verify("revoked FIFO waiter leaves future binary entry intact for real USE peer", displayed[0]["rows"][0][2] == "1" and displayed[1]["rows"][0][2] == "00ff80")
    command(administrator, f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*CHANGE)")
    receipt = command(sender, wait)
    verify("restored FIFO CHANGE peer consumes one exact receipt without replay", receipt["tables"][0]["rows"][0][3:5] == ["3", "00ff80"] and receipt["session"]["uid"] == 1001)
