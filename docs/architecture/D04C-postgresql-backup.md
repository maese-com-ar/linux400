# R07: PostgreSQL component backup and fresh-database restore

Decision, 2026-10-18: add `l400-pg-backup capture|verify|restore` for the entire
configured PostgreSQL database, using PostgreSQL18 client tools. This is a
component recovery increment, not SAVSYS, filesystem/application-wide backup,
selective restore, journal replay or installed disaster-recovery acceptance.

Capture exports one repeatable-read snapshot and passes it to `pg_dump -Fc`.
Table contents and structural inventory are fingerprinted in that same snapshot.
Concurrent transactions may continue; uncommitted cross-file changes are absent
as a whole. Sequences are not MVCC data: their restored state may be ahead and
contain gaps. Restore checks that owned sequences cannot reuse a captured ID.
No allocated journal sequence or receiver is treated as a recovery watermark.

The private package contains a custom archive, a manifest SHA256 record and a versioned manifest with
archive length/SHA256, table row counts/checksums, structural inventory, catalog
version and identity-domain observations. Publication uses a private staging
directory, fsync and no-replace rename; existing output is never overwritten.
The parent destination must be private and owned by the operator. Config files
and package files must be private regular files, with no final-component symlink.
Checksums detect accidental corruption, not a maliciously replaced package;
only trusted backups may be restored because PostgreSQL dumps contain SQL.

SQL ACLs are omitted and restore does not reassign recorded owners. Cluster roles/passwords and
job credentials are not exported. Restore uses the target administrator as the
owner, keeps catalog functions/tables private, and the runtime projects current
file authorities into fresh UID/job roles when opening sessions. Historical
actor role text remains unchanged. No old job is resumed. QTEMP is captured as
private database state, then removed by normal runtime startup cleanup; this
backup does not preserve running sessions or their uncommitted transactions.

The first format supports catalog7, ordinary permanent tables/views/owned
sequences, the project's schemas and plpgsql. Foreign tables, materialized or
partitioned tables, extra extensions/tablespaces, replication, foreign servers,
custom default privileges and unrelated schemas fail
explicitly. Capture and restore use one explicit local Unix socket and matching
major18 client/server tools, bounded operations, and no external transfer.
The default logical/dump budget is1GiB and each external tool has a300s timeout
(configurable to64GiB/3600s). SQL statements have30s deadlines. File-size
monitoring may briefly overshoot its budget and is not a filesystem quota;
these limits do not establish the roadmap's10GiB/RPO/RTO acceptance targets.

Restore accepts only an existing empty staging database with no other clients,
takes the runtime's database lease, verifies the package before changes and uses
one `pg_restore --single-transaction --exit-on-error` operation. It never cleans,
drops or replaces an existing database. After restore it checks schema/content
fingerprints and sequence safety before reporting success. If final validation
fails, the new target is unqualified and must remain isolated for inspection;
no source or existing data is replaced. Advisory leases do not constrain direct
administrator SQL, so the operator must keep the target isolated throughout.

Numeric authorities are not remapped. This first increment requires the same
live Unix namespace/boot, UID/GID mappings, and unchanged NSS account/group
observations. A different identity domain fails before target changes. This is
a conservative local PostgreSQL recovery contract, not cross-host/reboot
identity migration or proof of historical UID provenance. Library xattrs and
other filesystem objects must be supplied independently; matching PG contents
do not certify their consistency with messages, spool, scheduler or source files.

Still pending: coordinated application/filesystem checkpoints, signed/encrypted
packages, controlled identity remapping, cross-major upgrades, selective restore,
physical/WAL/PITR recovery, replay, installed/power-loss tests and the full
G09/RPO/RTO dataset and hardware requirements. No retention policy is added.
