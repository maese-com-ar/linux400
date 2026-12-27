# PTF maintenance

**Waimanu Linux® distribution**

Build an unsigned archive, sign it independently, distribute the three
verified files and apply them from trusted rescue media. The installed
system runs no distribution server. Neither a staging check nor a
distribution receipt authorizes a system change.

## Installed system

`WRKPTF` shows the base version, the level confirmed at this IPL and active
patch IDs and digests. Use F5 to refresh, F10 to switch to unsigned archive
review and F12 to return. The supervisor publishes `/run/l400/ptf-level`
after boot checks. If the record is missing, invalid or from another IPL,
inspect service health and use `DSPPTF` in rescue.

1. [Save and verify a disk image](BACKUP_RESTORE.md#full-disk-recovery).
   Shut down with `PWRDWNSYS`. Boot trusted rescue media, select option 6
   and run `DSPPTF`. This read-only view shows the confirmed level, allowed
   and revoked keys, loaded package, pending work and recent events.
2. Independently obtain the SHA-256 of the Ed25519 public key's DER
   SubjectPublicKeyInfo (SPKI). Verify it before using `TRUST`. The list
   starts empty. Register a new key the same way during rotation.
   `REVOKE` permanently blocks a fingerprint and cancels its loaded
   package and deferred application. Resolve any unconfirmed transition
   before changing trust.
3. On a separate ext4 volume labeled `L400PTF` place only `package.tar.gz`,
   `signature` and `public.pem` at the root. Run `LODPTF`. Rescue checks
   local trust, signature, full archive, installed level, destinations,
   modes and ELF compatibility without executing package code. Only one
   package can be loaded at a time.
4. Review `DSPPTF`. Select `APYPTF` with the ID and `NOW` to stage changes
   offline or `IPL` to defer until the next boot. On the published alpha.2
   image, use the first timing option to stage changes offline. `RMVPTF` removes only the
   top level. Confirm disk, action, ID and timing. Use `CANCEL` to cancel a
   deferred request or recover files from an unconfirmed change.
5. Boot from disk. The service checks files and services before confirming
   the new level. Interrupted replacements revert to the last confirmed
   state. A failed trial boot rolls back on the next IPL. Unknown file
   contents block service startup. Preserve the disk and review the
   recovery image before further changes.

### Installation requirements and limits

The installer records the base runtime version, profile, architecture and
file hashes in `/var/lib/l400/maintenance`. Older systems without an
inventory require a separate migration. Maintenance synchronizes originals,
intent records, replacements and directories. Only previously inventoried
regular files can change.

- Use an ID matching `[A-Z][A-Z0-9_]{0,31}`, unique among active levels.
  The origin must equal the current version. Keep major and minor versions
  unchanged and increase the patch number. At least one file must change.
  The inventory permits up to 128 active levels and 128 key entries.
- Use the exact [destination allowlist](../scripts/runtime/l400_ptf_payload.py).
  Programs under `/opt/l400/bin` require mode `0755`. A full-profile update
  touching the loader or `/opt/l400/hooks/l400-ebpf` must contain both
  files, with mode `0644` for the hook. ELF checks cover architecture,
  interpreter and segments. The signer must assess functional compatibility.
- Kernel, boot, verifier, account and schema changes require separate
  procedures. The legacy library's `apply_ptf`, `rollback_ptf` and
  `check_ptf` paths cannot perform signed rescue maintenance.

**Every file is limited to 2,000,000,000 bytes.** Installable PTFs have
these stricter bounds. Checks cover declared sizes and actual content.

| File | Limit |
| --- | --- |
| `package.tar.gz` | 64 MiB compressed and 64 MiB total expanded payload |
| `signature` | Exactly 64 bytes |
| `public.pem` | 8,192 bytes |

For larger changes, prepare independently usable patches with consecutive
origins and targets. Sign each separately. Keep required file pairs together.

## Build and inspect unsigned staging

On a trusted Linux station, select a reviewed executable for the target
architecture and runtime. In this example `$BUILD/l400cmd` is the intended
replacement binary and `$PTF_CREATE` is the trusted creator executable.

```sh
umask 077
mkdir -m 700 ptf-staging
"$PTF_CREATE" --id PTF001 --name "Update command client" \
  --origin-version 0.3.0 --target-version 0.3.1 \
  --release-date 2026-10-19 \
  --files "$BUILD/l400cmd:/opt/l400/bin/l400cmd:755" \
  --output ptf-staging/package.tar.gz
"$PTF_CREATE" --verify-staging ptf-staging/package.tar.gz
```

Supply one `--files` list of `source:destination[:mode]` entries. Choose
a new output in an existing private directory owned by the current user.
The general staging format permits 1–128 regular single-link sources,
256 MiB each, 512 MiB combined and 513 MiB for the archive. The smaller
installation limits still apply. Use unique ASCII basenames of 1–128
characters and unique, normalized absolute destinations. Modes range from
`0000` to `0777`. Invalid options return 2, build failures 1 and success 0.

The archive contains `manifest.toml` and `checksum.sha256` (both `0644`),
then `files/<basename>` entries carrying the actual tar modes. The manifest
records `id`, `name`, `version`, `origin_version`, `release_date` and
`description` under `[package]`. An omitted date stays empty. The `[files]`
table maps each basename to its destination string. The checksum file
covers the manifest and each relative payload path. Ordering is stable.
Tar UID, GID and timestamps and the gzip timestamp are zero.

The verifier checks structure, inventory, checksums and CRC without extraction
or execution. A successful inspection reports `UNSIGNED`. Invalid entries
appear as `REJECTED`. In the staging view, F4 shows each verified name,
destination, mode, size and SHA-256. An archive checksum alone cannot
establish origin or authenticate modes.

## Detached signature

Use a Linux host, Python and `/usr/bin/openssl`. Keep the Ed25519 private key on
the signing station as an unencrypted PKCS#8 PEM file owned by the signer,
with no group or other access. Provide the reviewer with a protected
Ed25519 SPKI PEM public key through an independent channel. The signature
is the raw 64-byte Ed25519 signature over the binary prefix
`b"Linux/400 PTF staging\x00Ed25519\x00v1\x00"` followed by **all bytes**
of the compressed archive.

Run the first command on the signing station and the second on the review
station. Use private output directories and fresh filenames.

```sh
python3 -I scripts/runtime/l400_ptf_signature.py sign ptf-staging/package.tar.gz \
  --validator "$PTF_CREATE" --private-key "$SIGNING_KEY" \
  --signature ptf-staging/signature

python3 -I scripts/runtime/l400_ptf_signature.py verify ptf-staging/package.tar.gz \
  --validator "$PTF_CREATE" --public-key "$TRUSTED_PUBLIC_KEY" \
  --trust-policy "$LOCAL_POLICY" --signature ptf-staging/signature
```

Provision the local policy independently. Use a regular file owned by
the operator or root with no group or other write access. The first line
is `L400-PTF-TRUST-V1`. Add up to 128 lines containing `allow` or `revoke`,
a space and the lowercase 64-digit SHA-256 of the DER SPKI. Each fingerprint
must occur once. During rotation allow both keys, then replace the old
entry with `revoke`. Unknown, revoked or duplicate keys fail the check.
Omitting `--trust-policy` checks only the explicitly supplied key.

Signing validates the staging copy before producing a signature. Verification
authenticates the copy before archive inspection. Budget two temporary copies,
prefix space and memory for OpenSSL's one-shot operation. The receipt identifies
the archive, public key and any policy by SHA-256. Check policy currency and
require `signature=VERIFIED` from `verify`. Both commands report
`application=NOT_AUTHORIZED`. Reverify after any change to the bytes.

## SERVICE distribution

Use the [external maintenance station](HANDOVER.md#external-maintenance-station)
or build from the repository on a Linux host with `renameat2`, Python 3.11 or later,
TLS 1.3 and `/usr/bin/openssl`.

```bash
umask 077
cargo build --locked --release -p l400-ptf-create
python3 -I -B scripts/build/build_ptf_server.py target/release/l400-ptf-server
```

Keep the trusted validator beside the distribution tool or pass
`--validator "$PTF_CREATE"`. Place the verified archive, signature and
matching public key in `$SOURCE` under the three exact names above. Use a
new destination under a private parent owned by the recipient. Independently
confirm ID, origin, profile, architecture and archive SHA-256. Provision a
current local policy per station. Set these Bash arrays on each station.

```bash
service=(target/release/l400-ptf-server)
expected=(--id PTF001 --origin 0.3.0 --profile full --arch x86_64
          --sha256 "$PTF_SHA256" --trust-policy "$LOCAL_POLICY")
```

### GitHub Releases

Use a connected maintenance station. The tool is pinned to the public
[Distribution releases](https://github.com/maese-com-ar/linux400-releases/releases)
repository. Each PTF has a separate release and the exact tag
`ptf-ID-origin-target-profile-arch`. The example
`ptf-PTF001-0.3.0-0.3.1-full-x86_64` illustrates a future update from the
numeric `0.3.0` base of `0.3.0-alpha.2`. Confirm availability, version,
digest and signer independently. The tool never selects `latest` or
downloads PTFs from an installation prerelease.

Fetch a published PTF anonymously into a new directory.

```bash
"${service[@]}" github-fetch "${expected[@]}" --target 0.3.1 \
  --output "$DESTINATION"
```

For authenticated downloads, add `--token-file "$READ_TOKEN_FILE"`.
Publication always requires a token. Store each token on a single line
in an operator-owned mode `0600` file outside the source tree and all
distribution media. Restrict it to `maese-com-ar/linux400-releases` with
**Contents** permission to [read assets](https://docs.github.com/en/rest/releases/assets)
or [publish releases](https://docs.github.com/en/rest/releases/releases)
as appropriate. A rejected token stops the transfer.

Publish only with explicit authorization for the tag and release.
Use the full 40-character lowercase hexadecimal SHA of the approved
commit in the public distribution repository. Keep the source revision
and artifact digests in the publication record.

```bash
"${service[@]}" github-publish "${expected[@]}" --target 0.3.1 \
  --token-file "$PUBLISH_TOKEN_FILE" --commit "$COMMIT" --source "$SOURCE"
```

Publication rejects existing tags, drafts and releases. The tool validates
the package, creates a draft, uploads and reads back all three assets,
rechecks the draft, asset identities, tag availability and signing policy,
then publishes without marking the release as latest. It checks the
published assets and tag commit. On failure inspect the release ID and
tag before retrying. A draft or unconfirmed publication may remain.
The tool never deletes or replaces remote assets automatically.

Check the receipt's tag, release ID, asset IDs, digest and signer. Only
move the three verified files to `L400PTF`. Continue with `LODPTF` and
`DSPPTF` in rescue.

### Local copy and mutual TLS

For offline delivery use the same independently confirmed values.

```bash
"${service[@]}" copy "${expected[@]}" --source "$SOURCE" --output "$DESTINATION"
```

For network delivery configure a dedicated CA and separate server and
client certificates with the appropriate roles. Include the server's
literal IP as a subject alternative name. Verify both certificates
independently and agree on each **DER certificate** SHA-256. The PTF
signing fingerprint covers the SPKI only. Protect unencrypted TLS private
keys with mode `0600`. Keep the PTF signing key off both endpoints.

Use the sender's interface address. Start the sender for one transfer.

```bash
"${service[@]}" serve "${expected[@]}" --source "$SOURCE" \
  --address "$IP" --port 9443 --ca "$CA" --cert "$SERVER_CERT" \
  --key "$SERVER_KEY" --peer-sha256 "$CLIENT_CERT_SHA256"
```

When the sender reports `SERVICE READY`, start the receiver.

```bash
"${service[@]}" fetch "${expected[@]}" --output "$DESTINATION" \
  --address "$IP" --port 9443 --ca "$CA" --cert "$CLIENT_CERT" \
  --key "$CLIENT_KEY" --peer-sha256 "$SERVER_CERT_SHA256"
```

The listener waits up to 120 seconds. Mutual TLS 1.3 uses ALPN `l400-ptf/1`.
The request carries a 32-byte NUL-padded ASCII ID and the 32-byte binary
digest. Three network-order 32-bit lengths precede the archive, signature
and public key in order. A clean TLS close is required. There is no
directory listing, path input or remote write operation.

Both endpoints validate signatures, content and request identity. The
sender checks revocation again before sending. The receiver checks before
publishing the entire directory without replacement. Ignore unpublished
`.l400-ptf-*` directories. If synchronization fails and the destination
exists, inspect it before retrying with a fresh name. Retain both receipts.
The sender confirms transmission and the receiver confirms verification
and local publication. Both report `NOT_AUTHORIZED` for application.
Rescue checks trust and installed state again.

## Verification and scope

Use temporary keys, loopback and simulated GitHub responses for these
tests. They require no production credentials or publication.

```sh
python3 -B scripts/test/test_ptf_signature.py --validator "$PTF_CREATE"
python3 -B scripts/test/test_ptf_service.py --validator "$PTF_CREATE"
python3 -B scripts/test/test_github_http.py
python3 -B scripts/test/test_ptf_github.py --validator "$PTF_CREATE"
```

Central key distribution, delegated online administration, dependencies
outside the linear patch chain and independent operator acceptance remain
open. SERVICE excludes tape delivery.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
