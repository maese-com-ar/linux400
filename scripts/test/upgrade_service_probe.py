"""Cross-check both frozen command catalogs and the existing SQL grants on a disposable root."""
from contextlib import closing
import os
from pathlib import Path
import sys

from order_report_probe import records, rows

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'runtime'))
import l400_upgrade as upgrade
import l400_upgrade_catalog as catalog


def exercise(base, previous, bins, run, runtime, sql, check):
    def digest():
        return upgrade.authority_digest(lambda _, query: sql(query))

    prior = base / 'QSYS'
    template = base.parent / 'template'
    run(bins / 'l400-bootstrap', '--root', template, '--quiet')
    plan = catalog.prepare(prior, template / 'QSYS')
    check('source is the exact earlier database-enabled catalog', plan.source_schema, catalog.RC18[0])
    listing = ('AUTL(UPGRANTS)', 'DOMAIN(*DATABASE)')
    with runtime(previous=previous) as connect, closing(connect()) as old:
        old.call('CRTPF', 'FILE(QGPL/UPDATA)', 'FIELDS(K:INT)', 'KEY(K)')
        old.write('QGPL/UPDATA', {'K': '19'})
        old.call('CRTAUTL', *listing)
        old.call('ADDAUTLE', *listing, 'USER(NOBODY)', 'AUT(*USE)', 'REV(1)')
        old.call('GRTOBJAUT', 'OBJ(QGPL/UPDATA)', 'OBJTYPE(*FILE)', *listing, 'REV(2)')
        grants = records(old, 'DSPAUTL', *listing)
        check('released runtime attached the list and member to a real file', len(grants), 3)
    before = digest()
    # The simulation never commits altered memberships. Hash from the
    # transaction to prove sensitivity without touching grants on disk.
    alternate = upgrade.authority_digest(lambda _, q: sql(
        "BEGIN; UPDATE l400_catalog.list_users SET authority=0 WHERE authority<>0; "
        "UPDATE l400_catalog.authorization_lists SET revision=revision+1; " + q + "; ROLLBACK"))
    check('trial digest detects authorization drift and rollback restores it',
          before != alternate and before == digest())
    original = catalog.read_entry(prior / 'WRKOUTQ')
    os.setxattr(prior / 'WRKOUTQ', catalog.COMMAND + 'params', b'changed')
    try:
        catalog.prepare(prior, template / 'QSYS')
    except ValueError:
        check('altered source definition fails before new commands appear',
              not (prior / 'WRKSAVF').exists())
    else:
        raise AssertionError('An altered source catalog passed preflight')
    os.setxattr(prior / 'WRKOUTQ', catalog.COMMAND + 'params', original[catalog.COMMAND + 'params'])
    plan = catalog.prepare(prior, template / 'QSYS')
    plan.apply()
    check('all previously installed identities and authorities are unchanged',
          all(catalog.read_entry(prior / name) == old | {k: plan.after[name][k] for k in catalog.DEFINITIONS}
              for name, old in plan.before.items()))
    with runtime() as connect, closing(connect()) as current:
        check('new runtime opens the existing file with the same grants and data',
              digest() == before and records(current, 'DSPAUTL', *listing) == grants
              and rows(current, 'SELECT k FROM qgpl.updata') == [['19']])
        current.call('WRKOUTQ')
        current.call('WRKSAVF')
        check('new commands have authenticated, executable definitions',
              current.call('DSPCMD', 'CMD(WRKSAVF)')['code'] == 'CPF0000')
