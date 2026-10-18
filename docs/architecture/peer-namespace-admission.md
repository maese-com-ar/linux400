# Unix peer admission across user namespaces

The authenticated service validates incoming kernel UID and primary GID before
NSS lookup, Session creation, QTEMP allocation or interactive history creation.
The protocol and command metadata schemas remain unchanged. Rejection uses the
existing CPF9898 response without a session.

Linux translates Unix socket credentials into the receiver's user namespace.
Unmapped IDs can become a configured overflow value, commonly 65534. That value
may also identify a real NSS account, so NSS lookup alone cannot establish which
principal connected. See the primary [Linux user_namespaces(7) documentation](https://man7.org/linux/man-pages/man7/user_namespaces.7.html).

For each incoming connection, the service reads fixed uid_map/gid_map paths from
authentic procfs, with no leaf symlinks and a 64KiB bound. A complete single-range
identity mapping admits valid kernel IDs, including real NOBODY 65534, without
reading /proc/sys. A restricted mapping additionally requires the actual kernel
overflowuid/overflowgid values. Both credentials must be mapped and differ from
their overflow values. Even a mapped overflow value remains ambiguous and is
rejected. This conservative rule may reject a legitimate overflow-numbered
account in a restricted namespace; it never substitutes another identity.

Missing, malformed, copied, non-procfs or oversized evidence fails closed. There
is no environment override, alternate path or client-supplied map. Namespace,
mount and NSS configuration are trusted service setup and are not modified by
the runtime or fixtures. This change gates new socket admissions; it does not
reclassify historical records created under an ambiguous identity. Such records
do not gain new identity provenance, and migration/operational acceptance remains
separate.

The original Cloud receiver exposes only 1000->outer0. A real UID 1 client in the
Docker domain previously obtained a NOBODY 65534 session. The restricted-domain
regression demonstrates that failure on the preserved old binary, then verifies
that both UID 1 and UID 65534 are rejected without allocating a job/history on the
new binary. Its mapped owner remains usable. The fixture changes no host maps,
sysctls, accounts or security configuration.

The positive authority matrix places runtime and clients together in a cached
Ubuntu container with private PID namespace, no added capabilities and no
network. PostgreSQL uses its cached separate container and a private Unix socket;
the database still requires password authentication. Root performs synthetic
bootstrap grants, while the tested owner is UID 1001 and peers are DAEMON 1 and
NOBODY 65534. The complete shared authority contract remains mandatory, including
PUBLIC versus EXCLUDE, SQL/native coherence, group grants, revocation, source
members, audit and restart. No requested UID may be translated into another.

The host database driver retains owner-only migration/transaction tests when
cross-namespace peers cannot be certified, explicitly records that block and
returns partial/exit2. It must not certify authority using an overflow account.
The positive same-domain matrix and negative boundary regression are independent
results, not a replacement of the blocked domain's identity evidence.

Run the following against prebuilt userspace artifacts:

```sh
python3 scripts/test/test_runtime_authority_domain.py --bin-dir target/debug --evidence output/authority-domain.json
python3 scripts/test/test_runtime_unmapped_peer.py --bin-dir target/debug --evidence output/unmapped-peer.json
```

The negative kernel fixture applies only to the actual singleton Cloud mapping;
other mappings return NOT EXECUTED/exit77. The positive matrix requires all its
UIDs and fails if any are unavailable. Neither result qualifies ARM64, installed
multiuser operation, full kernel enforcement or the ISO.
