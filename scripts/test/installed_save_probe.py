"""A09 selective save through the authenticated terminal under concurrent work."""
from contextlib import closing
import hashlib
import json
from pathlib import Path

from order_report_probe import records


def selective_save(runtime, terminal, check):
    path = Path('/l400/.save-files/FIRST.savf')
    target = 'OBJ(SAVEDATA/AMOUNT)'
    save = 'SAVF(FIRST)'
    key = 'DTAARA(SAVEDATA/AMOUNT)'
    args = [target, 'OBJTYPE(*DTAARA)', save]
    value = '9007199254740992.03'

    with runtime(), closing(terminal()) as admin, closing(terminal()) as writer, \
            closing(terminal('operone')) as owner, closing(terminal('opertwo')) as peer:
        admin.call('CRTLIB', 'LIB(SAVEDATA)')
        admin.call('CRTDTAARA', key, 'TYPE(*DEC)', 'LEN(18 2)', f'VALUE({value})')
        admin.call('GRTOBJAUT', 'OBJ(QSYS/SAVEDATA)', 'OBJTYPE(*LIB)', 'USER(*PUBLIC)', 'AUT(*USE)')
        admin.call('GRTOBJAUT', *args[:2], 'USER(OPERONE)', 'AUT(*USE)')
        admin.call('GRTOBJAUT', *args[:2], 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
        before = records(admin, 'DSPOBJD', *args[:2])
        grants = records(admin, 'DSPOBJAUT', *args[:2])
        owner.call('SAVOBJ', *args, succeeds=False)
        admin.call('STRCMTCTL')
        admin.call('SAVOBJ', *args, succeeds=False)
        admin.call('DLTOBJ', *args[:2], 'CONFIRM(*YES)', succeeds=False)
        admin.call('ROLLBACK')
        if path.exists():
            raise AssertionError('An invalid save published data')
        writer.call('CRTPF', 'FILE(QGPL/OTHERPF)', 'FIELDS(K:INT)', 'KEY(K)', 'UNIQUE(*YES)')
        writer.call('STRCMTCTL')
        writer.call('STRSQL', 'INSERT INTO qgpl.otherpf(k) VALUES (1)')
        saved, = records(admin, 'SAVOBJ', *args)
        writer.call('ROLLBACK')
        pin = saved['SHA256']
        trusted = f'SHA256({pin})'
        check('active selective save keeps the unrelated SQL transaction independent',
              hashlib.sha256(path.read_bytes()).hexdigest() == pin and value not in json.dumps(saved)
              and writer.call('STRSQL', 'SELECT count(*) FROM qgpl.otherpf')['tables'][0]['rows'] == [['0']]
              and (path.stat().st_mode & 0o777) == 0o600 and (path.parent.stat().st_mode & 0o777) == 0o700)
        admin.call('SAVOBJ', *args, succeeds=False)
        admin.call('DSPSAVF', save, 'SHA256('+'0'*64+')', succeeds=False)
        peer.call('DSPSAVF', save, trusted, succeeds=False)
        check('save digest and object scope survive refusal to overwrite',
              records(admin, 'DSPSAVF', save, trusted) == [saved])
        admin.call('RSTOBJ', *args, trusted, 'CONFIRM(*YES)', succeeds=False)
        # The original job can publish only after its transaction ended.
        admin.call('DLTOBJ', *args[:2], 'CONFIRM(*YES)')
        owner.call('RTVDTAARA', key, succeeds=False)
        admin.call('RSTOBJ', *args, trusted, succeeds=False)
        admin.call('RSTOBJ', 'OBJ(SAVEDATA/OTHER)', *args[1:], trusted, 'CONFIRM(*YES)', succeeds=False)
        owner.call('RSTOBJ', *args, trusted, 'CONFIRM(*YES)', succeeds=False)
        damaged = path.with_name('BAD.savf')
        with damaged.open('xb') as stream:
            damaged.chmod(0o600)
            stream.write(path.read_bytes()[:-1])
        admin.call('DSPSAVF', 'SAVF(BAD)', trusted, succeeds=False)
        admin.call('RSTOBJ', *args[:2], 'SAVF(BAD)', trusted, 'CONFIRM(*YES)', succeeds=False)
        admin.call('RTVDTAARA', key, succeeds=False)
        check('truncated copy rejected before publication', not Path('/l400/SAVEDATA/AMOUNT').exists())

    with runtime(), closing(terminal()) as admin, closing(terminal('operone')) as allowed, \
            closing(terminal('opertwo')) as denied:
        check('restore after restart matches the original authenticated receipt',
              records(admin, 'RSTOBJ', *args, trusted, 'CONFIRM(*YES)') == [saved])
        denied.call('RTVDTAARA', key, succeeds=False)
        admin.call('RSTOBJ', *args, trusted, 'CONFIRM(*YES)', succeeds=False)
        check('same object identity, decimal and grants restored without duplicate publication',
              allowed.call('RTVDTAARA', key)['message'] == value
              and records(admin, 'DSPOBJD', *args[:2]) == before
              and records(admin, 'DSPOBJAUT', *args[:2]) == grants)


def queue_saves(runtime, terminal, check):
    """Capture a bounded keyed queue and a FIFO through the live catalog."""
    cases = [
        ("SAVFIFO", [], [("", "00ff80"), ("", ""), ("", "410042")]),
        ("SAVKEY", ["SEQ(*KEYED)", "KEYLEN(1)"],
         [("42", "aa"), ("41", "00ff80"), ("41", "aabb")]),
    ]
    snapshots = {}
    with runtime(), closing(terminal()) as admin, closing(terminal("operone")) as peer:
        admin.call("CRTLIB", "LIB(SAVQUEUES)")
        admin.call("GRTOBJAUT", "OBJ(QSYS/SAVQUEUES)", "OBJTYPE(*LIB)", "USER(*PUBLIC)", "AUT(*USE)")
        for name, options, messages in cases:
            obj = f"SAVQUEUES/{name}"
            queue = f"DTAQ({obj})"
            key = ["KEYHEX(41)"] if options else []
            kind = [f"OBJ({obj})", "OBJTYPE(*DTAQ)"]
            save = f"SAVF({name})"
            admin.call("CRTDTAQ", queue, *options, "MAXENTRIES(3)", "MAXBYTES(12)")
            for tag, data in messages:
                args = [f"KEYHEX({tag})"] if tag else []
                admin.call("SNDDTAQ", queue, *args, f"DATAHEX('{data}')")
            admin.call("GRTOBJAUT", *kind, "USER(*PUBLIC)", "AUT(*EXCLUDE)")
            admin.call("GRTOBJAUT", *kind, "USER(OPERONE)", "AUT(*USE)")
            before, = records(admin, "DSPDTAQ", queue, *key)
            grants = records(admin, "DSPOBJAUT", *kind)
            peer.call("SAVOBJ", *kind, save, succeeds=False)
            receipt, = records(admin, "SAVOBJ", *kind, save)
            pin = f"SHA256({receipt['SHA256']})"
            admin.call("SAVOBJ", *kind, save, succeeds=False)
            admin.call("RSTOBJ", *kind, save, pin, "CONFIRM(*YES)", succeeds=False)
            admin.call("DSPSAVF", save, "SHA256(" + "0" * 64 + ")", succeeds=False)
            check(f"{name} save includes limits and authority without consuming messages",
                  receipt["OBJECT"] == obj and receipt["TYPE"] == "*DTAQ"
                  and "00ff80" not in json.dumps(receipt) and records(admin, "DSPDTAQ", queue, *key) == [before]
                  and records(admin, "DSPSAVF", save, pin) == [receipt])
            admin.call("DLTOBJ", *kind, "CONFIRM(*YES)")
            admin.call("RSTOBJ", "OBJ(SAVQUEUES/NEWNAME)", kind[1], save, pin, "CONFIRM(*YES)", succeeds=False)
            admin.call("RSTOBJ", kind[0], "OBJTYPE(*DTAARA)", save, pin, "CONFIRM(*YES)", succeeds=False)
            peer.call("RSTOBJ", *kind, save, pin, "CONFIRM(*YES)", succeeds=False)
            restored, = records(admin, "RSTOBJ", *kind, save, pin, "CONFIRM(*YES)")
            check(f"{name} restored only at the missing original queue", restored == receipt
                  and records(admin, "DSPOBJAUT", *kind) == grants)
            snapshots[name] = before

    with runtime(), closing(terminal()) as admin, closing(terminal("operone")) as peer, \
            closing(terminal("opertwo")) as denied:
        for name, options, messages in cases:
            queue = f"DTAQ(SAVQUEUES/{name})"
            key = ["KEYHEX(41)"] if options else []
            view, = records(peer, "DSPDTAQ", queue, *key)
            denied.call("DSPDTAQ", queue, *key, succeeds=False)
            admin.call("SNDDTAQ", queue, *key, "DATAHEX(cc)", succeeds=False)
            high = -1
            for tag, value in sorted(messages, key=lambda item: item[0]):
                args = [f"KEYHEX({tag})"] if tag else []
                got, = records(admin, "RCVDTAQ", queue, *args, "RCVFMT(*HEX)")
                high = max(high, int(got["SEQUENCE"]))
                if got["DATA_HEX"] != value or (tag and got["KEYHEX"] != tag):
                    raise AssertionError(f"{name} restored payload order differs")
            admin.call("SNDDTAQ", queue, *key, "DATAHEX(cc)")
            final, = records(admin, "RCVDTAQ", queue, *key, "RCVFMT(*HEX)")
            check(f"{name} preserves identity, authority, ordering, capacity and allocator after restart",
                  view["ID"] == snapshots[name]["ID"] and view["COUNT"] == snapshots[name]["COUNT"]
                  and final["DATA_HEX"] == "cc" and int(final["SEQUENCE"]) > high)
