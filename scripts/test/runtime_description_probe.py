"""Operator descriptions reflect the catalog, job snapshot and visible relations."""
from runtime_dds_probe import line


def exercise(first, second, admin, check):
    def describe(file='QGPL/FDMAIN', kind='*ALL', session=first):
        return session.call('DSPFD', f'FILE({file})', f'TYPE({kind})', structured=True)['tables']

    def members(session=first, file='QGPL/FDMAIN'):
        return describe(file, '*MBR', session)[0]['rows']

    def relations(file='QGPL/FDMAIN', session=first, *arguments):
        return session.call('DSPDBR', f'FILE({file})', *arguments, structured=True)['tables'][0]['rows']

    source = (line('R', 'FDRECORD', keyword="TEXT('Record description')") +
              line(name='GRP', length='4', datatype='A') +
              line(name='AMOUNT', length='9', datatype='P', scale='2', keyword='ALWNULL') +
              line('K', 'GRP', keyword='DESCEND') + line('K', 'AMOUNT'))
    first.call('CRTPF', 'FILE(QGPL/FDMAIN)', "DDS('"+source.replace("'", "''")+"')")
    first.call('CHGOBJD', 'OBJ(QGPL/FDMAIN)', "TEXT('File description á')")
    first.call('ADDPFM', 'FILE(QGPL/FDMAIN)', 'MBR(EMPTY)')
    first.call('ADDPFM', 'FILE(QGPL/FDMAIN)', 'MBR(SECOND)')
    for amount in ['1', '2', '3']:
        first.write('QGPL/FDMAIN', {'GRP': 'A', 'AMOUNT': amount})
    first.sql('DELETE FROM qgpl.fdmain WHERE rrn=2')
    first.write('QGPL/FDMAIN', {'GRP': 'B', 'AMOUNT': None}, 'MBR(SECOND)')
    tables = describe()
    attributes = dict(zip(tables[0]['columns'], tables[0]['rows'][0]))
    check('DSPFD reports authorized catalog attributes without physical paths',
          attributes['FILE']=='FDMAIN' and attributes['ATTRIBUTE']=='PF' and
          attributes['OWNER_UID']==str(first.info['uid']) and attributes['TEXT']=='File description á' and
          attributes['FIELDS']=='2' and attributes['KEYS']=='2' and attributes['ACCESS']=='*KEYED' and attributes['UNIQUE']=='*NO')
    check('DSPFD access path exposes composite direction and NULL placement', tables[1]['rows'],
          [['1','GRP','DESC','FIRST'], ['2','AMOUNT','ASC','LAST']])
    check('DSPFD distinguishes record-format text from object text', tables[2]['rows'], [['FDRECORD','2','Record description']])
    check('DSPFD member statistics preserve holes and empty members', tables[3]['rows'],
          [['EMPTY','*NO','0','0'], ['PF_MEMBER','*YES','2','3'], ['SECOND','*NO','1','1']])
    check('DSPFD member list is alphabetical and marks the default', describe(kind='*MBRLIST')[0]['rows'],
          [['EMPTY','*NO'], ['PF_MEMBER','*YES'], ['SECOND','*NO']])
    check('DSPFD requested sections retain request order', [t['columns'][0] for t in describe(kind='*MBRLIST *ACCPTH')], ['MEMBER','KEY_SEQUENCE'])
    first.call('STRCMTCTL')
    first.write('QGPL/FDMAIN', {'GRP': 'A', 'AMOUNT': '4'})
    check('DSPFD counts pending writes only in the owning job snapshot', members()[1][2:] == ['3','4'] and members(second)[1][2:]==['2','3'])
    first.call('ROLLBACK')
    check('DSPFD count reverts after rollback', members()[1][2:], ['2','3'])
    first.call('OVRDBF', 'FILE(FDMAIN)', 'TOFILE(QGPL/FDABSENT)', 'OVRSCOPE(*JOB)')
    check('file descriptions keep their explicit target despite program overrides', len(members()), 3)
    first.call('DLTOVR', 'FILE(FDMAIN)', 'LVL(*JOB)')

    lf = line('R', 'FDLOGFMT', keyword='PFILE(QGPL/FDMAIN)') + line('K', 'AMOUNT', keyword='DESCEND')
    first.call('CRTLF', 'FILE(QGPL/FDLOG)', "DDS('"+lf.replace("'","''")+"')")
    logical = describe('QGPL/FDLOG')
    attr = dict(zip(logical[0]['columns'], logical[0]['rows'][0]))
    check('DSPFD logical description identifies base and own access path',
          attr['ATTRIBUTE']=='LF' and attr['BASE_FILE']=='FDMAIN' and attr['BASE_LIBRARY']=='QGPL' and
          logical[1]['rows']==[['1','AMOUNT','DESC','FIRST']] and logical[2]['rows'][0][0]=='FDLOGFMT' and logical[3]['rows']==members())
    check('DSPDBR reports data-sharing dependents', relations(), [['QGPL','FDMAIN','','QGPL','FDLOG','','*DATA']])
    check('DSPDBR member relation carries the selected member', relations('QGPL/FDMAIN', first, 'MBR(SECOND)'),
          [['QGPL','FDMAIN','SECOND','QGPL','FDLOG','SECOND','*DATA']])
    check('DSPDBR on a leaf logical file has no dependents', relations('QGPL/FDLOG'), [])
    first.call('CRTLF', 'FILE(QTEMP/LOCALPATH)', 'SRCFILE(QGPL/FDMAIN)', 'KEY(GRP)')
    second.call('CRTLF', 'FILE(QTEMP/OTHERPATH)', 'SRCFILE(QGPL/FDMAIN)', 'KEY(GRP)')
    check('DSPDBR includes own QTEMP and excludes another same-UID job', [r[4] for r in relations()], ['FDLOG','LOCALPATH'])
    check('dependent visibility follows the querying job', [r[4] for r in relations(session=second)], ['FDLOG','OTHERPATH'])
    first.call('RNMOBJ', 'OBJ(QGPL/FDMAIN)', 'NEWNAME(FDRENAMED)')
    first.call('RNMOBJ', 'OBJ(QGPL/FDLOG)', 'NEWNAME(FDNEWLF)')
    renamed = dict(zip(describe('QGPL/FDNEWLF','*ATR')[0]['columns'], describe('QGPL/FDNEWLF','*ATR')[0]['rows'][0]))
    check('descriptions resolve renamed dependencies by object identity', renamed['BASE_FILE']=='FDRENAMED' and relations('QGPL/FDRENAMED')[0][4]=='FDNEWLF')
    first.call('CPYOBJ', 'OBJ(QGPL/FDRENAMED)', 'TOOBJ(QGPL/FDCOPY)')
    check('copied PF describes its own members without inheriting LF dependents', members(file='QGPL/FDCOPY')==members(file='QGPL/FDRENAMED') and relations('QGPL/FDCOPY')==[])
    first.call('CRTPF', 'FILE(QGPL/FDARRIVAL)')
    check('arrival-sequence file has no declared key entries', describe('QGPL/FDARRIVAL','*ACCPTH')[0]['rows'], [])
    check('inline file format is explicitly unnamed', describe('QGPL/FDARRIVAL','*RCDFMT')[0]['rows'], [['','2','']])
    for command, arguments in [
        ('DSPFD', ['TYPE(*ATR *ATR)']), ('DSPFD', ['TYPE(*ALL *MBR)']),
        ('DSPFD', ['TYPE(*SELECT)']), ('DSPFD', ['OUTPUT(*PRINT)']),
        ('DSPFD', ['OUTPUT(*OUTFILE)', 'OUTFILE(QGPL/DENIED)']),
        ('DSPDBR', ['MBR(ABSENT)']), ('DSPDBR', ['RCDFMT(*ALL)']),
        ('DSPDBR', ['OUTPUT(*PRINT)']), ('DSPDBR', ['UNSUPPORTED(*YES)']),
    ]:
        refusal = first.call(command, 'FILE(QGPL/FDRENAMED)', *arguments, succeeds=False)
        assert 'NotSent' in refusal['message'], refusal
    check('description commands reject unsupported and ambiguous requests', True)
    first.call('DSPFD', 'FILE(QGPL/FD*)', succeeds=False)
    first.call('DSPDBR', 'FILE(QGPL/*ALL)', succeeds=False)
    oid = admin("SELECT id FROM l400_catalog.objects WHERE name='FDARRIVAL'")
    admin(f"INSERT INTO l400_catalog.members(object_id,name) SELECT {oid},'M'||i FROM generate_series(1,1000) i")
    try:
        failed = first.call('DSPFD', 'FILE(QGPL/FDARRIVAL)', 'TYPE(*MBRLIST)', succeeds=False)
        check('DSPFD refuses oversized member lists without silent truncation', '1000' in failed['message'] and 'NotSent' in failed['message'])
    finally:
        admin(f"DELETE FROM l400_catalog.members WHERE object_id={oid} AND name<>'PF_MEMBER'")
    check('description limit failure leaves the data connection usable', '1 row(s)' in first.sql('SELECT 1'))
