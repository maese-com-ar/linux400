# Offline release handover

The handover binds both media profiles, source revision, operator notes,
manuals and transfer tools to a technical review. Preparation, signing,
acceptance and publication approval are separate decisions.

## Prepare the package

1. Preserve the tested installations and original evidence directories
   (`$FULL` and `$DEGRADED`). Complete the [qualification record](plan/gates/README.md).
   Run `scripts/test/candidate_review.py` with the evidence for this pair of
   media and `--report "$REVIEW" --operator-notes "$NOTES"`. Exit 1 permits
   a private rehearsal with outstanding checks. Exit 2 means invalid inputs.
   A public handover requires a clean review and separate approvals for the
   same artifacts.
2. Match the generated `L400-REVIEW-SHA256` line against the report digest.
   Keep that line exactly once. Complete the notes with version details,
   current procedures, limitations, reviewed licenses and notices. Exclude
   secrets, participant records, internal locations and test machine IDs.
   Regenerate the notes and reconsider decisions whenever the report changes.
3. Use a trusted station with the reviewed commit history, [verified inputs](DEPENDENCIES.md),
   private directories and room for both media copies. Choose new output paths.

```sh
umask 077
python3 -B scripts/build/release_attestation.py verifier "$VERIFIER"
python3 -B scripts/build/release_attestation.py prepare "$HANDOVER" \
  --full "$FULL" --degraded "$DEGRADED" --review "$REVIEW" --notes "$NOTES"
```

Preparation compares each reviewed manifest, copies and rereads the five
boot artifacts per profile, checks shared build inputs and packages the
manuals, tools and application sources with `git archive` from the exact
commit. QA retains the review file. The package records its digest and
pending checks. `RELEASE` is written last. If absent, preserve diagnostics
and retry in a new directory. Changes to versions, binaries or manifests
require another review. Changes to notes also invalidate the signature.

## Sign and distribute trust material

The release owner must independently check the commit, version, candidate,
report and `RELEASE` digests, licenses and profile decisions. Stop on any
discrepancy. After authorization, sign **all bytes** of `RELEASE` on the
external signing station, including the `Linux/400 distribution Ed25519 v1`
domain line and UTF-8 JSON. Preserve line endings. Keep the private key on
that station and supply a detached 64-byte Ed25519 signature.

Through a separate trusted channel, deliver the portable verifier, its
SHA-256, the expected `RELEASE` digest, Ed25519 public key in PEM format
and local trust policy. Keep distribution, PTF and rescue keys separate.
The policy must be a regular file owned by the operator or root without
group or other write access. Start with `L400-RELEASE-TRUST-V1`. For each
key add one line containing `allow` or `revoke`, a space and the lowercase
SHA-256 of the DER SubjectPublicKeyInfo.

## Verify on receipt

Use Linux with Python 3.11 or later, `/proc` and Ed25519 support in
`/usr/bin/openssl`. Work from a read-only copy. Check the verifier digest
independently before running it. Keep the signature, public key and policy
outside the received directory. Save the output in the operator record.

```sh
python3 -I -B "$VERIFIER" verify "$HANDOVER" \
  --statement-sha256 "$EXPECTED_RELEASE_SHA256" \
  --public-key "$PUBLIC_KEY" --trust-policy "$POLICY" --signature "$DETACHED"
```

Proceed only on exit 0, `signature` equal to `VERIFIED`, an empty `pending`
list and matching external approval. The verifier always reports
`publication` as `NOT_AUTHORIZED`. On failure, isolate the package, retain
the digests and request another copy through the distribution channel.
Never trust a replacement key supplied by the received media.

Read `release-notes.md`. Extract `manuals-and-ordapp.tar` into an empty
directory. Use `docs`, `examples/order_entry` and `examples/order_close`
as directed by the release notes. An independent operator records first
boot, application use and recovery from the handover.

The archive contains the operating, console, recovery, maintenance, order
search, architecture, requirements and handover guides. Links to development
tools, source files and planning records refer to the matching source
checkout. The operator can perform the documented handover offline.

## External maintenance station

Build from the verified archive on an isolated Linux station with Python
3.11 or later, TLS 1.3, `renameat2` and OpenSSL. No checkout or Internet
connection is needed for this step.

```sh
umask 077
python3 -I -B scripts/build/build_ptf_server.py ./l400-ptf-server.pyz
python3 -I -B scripts/build/build_ptf_server.py --tool savsys ./l400-savsys-transfer
```

For PTFs on x86_64, copy the static `/opt/l400/bin/l400-ptf-create` from
the verified medium beside the first executable as `l400-ptf-create`.
Follow [SERVICE distribution](PTF_FORMAT.md#service-distribution) with
`service=(./l400-ptf-server.pyz)`. Only the station publishing to or
fetching from [GitHub Releases](PTF_FORMAT.md#github-releases) needs
Internet access and a private token. [Encrypted backup transfer](BACKUP_RESTORE.md#encrypted-backup-transfer)
uses the second tool alone. Provision station policies, certificates and
identities independently.
