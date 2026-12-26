"""Verify time cuts against real transactions in a disposable PostgreSQL service."""
from contextlib import closing
from runtime_dds_probe import line
from runtime_journal_receiver_probe import command, create


def recover(job, file, snapshot, target, *args, succeeds=True):
    result = command(job, file, 'RECOVER', f"RCV({snapshot['RCV']})", f"RCVID({snapshot['RCVID']})",
                     f'TOFILE({target})', 'CONFIRM(*YES)', *args, succeeds=succeeds)
    if not succeeds:
        return result
    table, = result['tables']
    row, = table['rows']
    return dict(zip(table['columns'], row, strict=True))


def exercise(connect, admin, check, *, tracking=True):
    file = 'QGPL/TIMELOG'
    with closing(connect()) as owner, closing(connect()) as slow, closing(connect()) as other:
        check('journal fixture has the requested commit clock', admin('SHOW track_commit_timestamp'),
              'on' if tracking else 'off')
        owner.call('CRTPF', f'FILE({file})')
        empty = create(owner, file, 'START')
        start = recover(owner, file, empty, 'QTEMP/EMPTY')
        check('empty receiver restores a usable default member', start['RECORDS'] == '0' and start['MEMBERS'] == '1')
        owner.write('QTEMP/EMPTY', {'KEY': 'A', 'DATA': 'only in this job'})
        other.call('DSPPFM', 'FILE(QTEMP/EMPTY)', succeeds=False)

        for member in ['FAST', 'SLOW']:
            owner.call('ADDPFM', f'FILE({file})', f'MBR({member})')
        owner.write(file, {'KEY': 'A', 'DATA': 'previous'})
        owner.write(file, {'KEY': 'B', 'DATA': 'to delete'})
        slow.call('STRCMTCTL')
        slow.write(file, {'KEY': 'S', 'DATA': 'late commit'}, 'MBR(SLOW)')
        owner.call('STRCMTCTL')
        owner.write(file, {'KEY': 'F', 'DATA': 'first commit'}, 'MBR(FAST)')
        owner.write(file, {'DATA': 'confirmed'}, 'RRN(1)')
        owner.sql('DELETE FROM qgpl.timelog WHERE rrn=2')
        owner.call('COMMIT')
        earlier = create(owner, file, 'EARLY')
        cutoff = admin("""SELECT to_char(clock_timestamp() AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"')""")
        slow.call('COMMIT')
        owner.call('STRCMTCTL')
        owner.write(file, {'DATA': 'discarded'}, 'RRN(1)')
        owner.call('ROLLBACK')
        owner.write(file, {'DATA': 'current'}, 'RRN(1)')
        end = create(owner, file, 'FINAL')
        check('committed late allocation has the lower sequence number',
              admin(f"""SELECT (min(sequence) FILTER (WHERE member='SLOW') <
                      min(sequence) FILTER (WHERE member='FAST'))::text FROM l400_catalog.journal
                      WHERE object_id={end['OBJECT_ID']}""") == 'true')
        check('rollback is absent from both receivers', (earlier['ENTRIES'], end['ENTRIES']) == ('5', '7'))
        before = recover(owner, file, earlier, 'QTEMP/BEFORE')
        check('a sealed snapshot replays updates and deletes without a sequence cutoff',
              before['RECORDS'] == '2' and before['MEMBERS'] == '2' and before['ATUTC'] == '*RECEIVER')
        owner.call('DSPPFM', 'FILE(QTEMP/BEFORE)', 'MBR(SLOW)', succeeds=False)
        check('recovery returns only metadata', all(value not in str(before) for value in ['confirmed', 'first commit']))
        owner.call('CHGCURLIB', 'LIB(QTEMP)')
        check('source and recovered data remain independent', 'confirmed' in owner.sql('SELECT * FROM "before"')
              and 'current' in owner.sql('SELECT * FROM qgpl.timelog'))
        owner.write('QTEMP/BEFORE', {'KEY': 'NEXT', 'DATA': 'fresh'})
        check('deleted RRNs remain holes in the new member',
              'fresh' in owner.sql('SELECT data FROM "before" WHERE rrn=3'))

        owner.call('STRCMTCTL')
        recover(owner, file, end, 'QTEMP/BLOCK', succeeds=False)
        owner.call('ROLLBACK')
        for target in ['QGPL/BEFORE', 'NEWFILE', 'QTEMP/BEFORE', 'QTEMP/INVALID/NAME']:
            recover(owner, file, end, target, succeeds=False)
        recover(owner, file, dict(end, RCVID=earlier['RCVID']), 'QTEMP/BLOCK', succeeds=False)
        recover(owner, file, earlier, 'QTEMP/BLOCK', f'ATUTC({cutoff})', succeeds=False)
        owner.call('DSPPFM', 'FILE(QTEMP/BLOCK)', succeeds=False)
        check('recovery refuses current transactions, permanent or occupied targets and stale receipts',
              'fresh' in owner.sql('SELECT * FROM "before"'))
        if tracking:
            def points(*args):
                return command(owner, file, 'POINTS', 'RCV(FINAL)', f"RCVID({end['RCVID']})", *args)['tables']

            owner.call('STRCMTCTL')
            owner.write(file, {'DATA': 'pending'}, 'RRN(1)')
            table, page = points('MAXENT(1)')
            following, last = points(f'FROMID({page["rows"][0][2]})')
            check('commit-time pages group a complete transaction and expose no images',
                  table['columns'] == ['ID', 'ATUTC', 'ENTRIES', 'CUMULATIVE']
                  and len(table['rows']) == 1 and page['rows'][0][2] == '2'
                  and following['rows'][-1][-1] == '7' and last['rows'][0][2] is None
                  and 'pending' not in str((table, following)))
            check('timeline inspection leaves the caller transaction open', 'pending' in owner.sql('SELECT * FROM qgpl.timelog'))
            owner.call('ROLLBACK')
            result = recover(owner, file, end, 'QTEMP/ATPOINT', f'ATUTC({cutoff})')
            check('a UTC cut includes the entire earlier commit', result['ENTRIES'] == '5'
                  and result['RECORDS'] == '2' and result['ATUTC'] == cutoff
                  and 'confirmed' in owner.sql('SELECT * FROM atpoint')
                  and 'first commit' in owner.call('DSPPFM', 'FILE(QTEMP/ATPOINT)', 'MBR(FAST)')['message'])
            owner.call('DSPPFM', 'FILE(QTEMP/ATPOINT)', 'MBR(SLOW)', succeeds=False)
            check('time cut ignores the lower sequence which committed later',
                  'discarded' not in owner.sql('SELECT * FROM atpoint'))
            stamp = admin(f"""SELECT to_char(pg_xact_commit_timestamp(transaction_id::xid) AT TIME ZONE 'UTC',
                            'YYYY-MM-DD"T"HH24:MI:SS.US"Z"') FROM l400_catalog.journal
                            WHERE object_id={end['OBJECT_ID']} AND member='FAST'""")
            check('printed times use the actual commit and count rows in the same transaction',
                  any(row[1:] == [stamp, '3', '5'] for row in following['rows']))
            exact = recover(owner, file, end, 'QTEMP/EXACT', f'ATUTC({stamp})')
            check('the exact commit timestamp is inclusive', exact['ENTRIES'] == result['ENTRIES'])
        else:
            command(owner, file, 'POINTS', 'RCV(FINAL)', f"RCVID({end['RCVID']})", succeeds=False)
            recover(owner, file, end, 'QTEMP/ATPOINT', f'ATUTC({cutoff})', succeeds=False)
            owner.call('DSPPFM', 'FILE(QTEMP/ATPOINT)', succeeds=False)
            check('disabled commit tracking never falls back to allocation time', True)
        latest = recover(owner, file, end, 'QTEMP/RECENT')
        check('sealed observation includes the late commit',
              latest['RECORDS'] == '3' and 'late commit' in owner.call('DSPPFM', 'FILE(QTEMP/RECENT)', 'MBR(SLOW)')['message'])
        check('journal recovery audit binds the receiver, actor and destination',
              admin(f"""SELECT count(*) FROM l400_catalog.object_audit WHERE operation='JRNRECOVER'
                      AND object_id={latest['ID']} AND actor_uid={owner.info['uid']}
                      AND before_object->>'receiver_id'='{end['RCVID']}' AND job_id='{owner.info['job_id']}'"""), '1')

        # Keep the logical size constant, so that the live comparison must
        # catch the substitution. Restore the fixture before other probes.
        def replace(old, new):
            admin(f"""UPDATE l400_catalog.journal_receiver_entries
                       SET after_image=jsonb_set(after_image,'{{data}}','"{new}"')
                       WHERE receiver_id={end['RCVID']} AND after_image->>'data'='{old}'""")
        replace('current', 'altered')
        try:
            recover(owner, file, end, 'QTEMP/REJECT', succeeds=False)
            owner.call('DSPPFM', 'FILE(QTEMP/REJECT)', succeeds=False)
            check('modified images cannot publish even a partial result',
                  'current' in other.sql('SELECT * FROM qgpl.timelog'))
        finally:
            replace('altered', 'current')
        money = 'QGPL/TIMEMONEY'
        value = '12345678901234567890123456789.47'
        dds = (line(keyword='UNIQUE') + line('R', 'PAYMENT') +
               line(name='ID', length='5', datatype='P', scale='0') +
               line(name='AMOUNT', length='31', datatype='P', scale='2', keyword='ALWNULL') +
               line('K', 'ID'))
        owner.call('CRTPF', f'FILE({money})', f"DDS('{dds}')")
        owner.sql(f'INSERT INTO qgpl.timemoney(id,amount) VALUES (1,{value}),(2,NULL)')
        original = create(owner, money, 'EXACT')
        owner.sql('UPDATE qgpl.timemoney SET amount=0')
        recover(owner, money, original, 'QTEMP/AMOUNTS')
        check('31-digit decimal scale and SQL NULL survive recovery',
              value in owner.sql('SELECT amount FROM amounts WHERE id=1')
              and '2' in owner.sql('SELECT id FROM amounts WHERE amount IS NULL'))
        owner.sql('INSERT INTO amounts(id,amount) VALUES(2,9.00)', succeeds=False)
        check('recovered PF enforces unique keys and keeps source edits', value not in owner.sql('SELECT * FROM qgpl.timemoney'))
        owner.call('SIGNOFF')
        check('signoff retires the recovered files', admin(
              f"SELECT count(*) FROM l400_catalog.objects WHERE scope='{owner.info['job_id']}'"), '0')
