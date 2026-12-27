# Offline release handover

**Waimanu Linux® distribution**

The handover binds both media profiles, source revision, operator notes,
manuals and transfer tools to a technical review. Preparation, signing,
acceptance and publication approval are separate decisions.

## Private evaluation

Use the [local preview builder](../scripts/build/private_preview.py) for
an unsigned preliminary build on a Linux host. Use a clean checkout of the tested
revision. Keep the build tree outside the checkout. Under `$WORK`, keep
the two original directories `full` and `degraded`. Each holds its named
ISO, `components.json`, `live` and `install`. Degraded also requires
`live-postgres`. Run the [installed checks](plan/gates/System-qualification.md)
with both terminal sizes, order console, recovery and maintenance. Full
requires the kernel checks.

For a complete release candidate use the original
`rc-evidence/$VERSION` subdirectory under each profile. Supply `--rc` to
the preview builder. It replays both candidate records, including the
installed kernel policy on Full and the order exercise on Degraded.
A missing or mismatched record stops packaging.

Keep each independent upgrade trial under `$WORK/<profile>/upgrade`.
To include the upgrade and rollback results, append both
`--upgrade-full "$OLD_FULL_ISO" "$OLD_FULL_SHA" "$OLD_COMMIT"` and
`--upgrade-degraded "$OLD_DEGRADED_ISO" "$OLD_DEGRADED_SHA" "$OLD_COMMIT"`.
Obtain these pins from the previous candidate before starting the
exercise. The verifier compares the application digest and catalog
levels before and after the change and on the restored system.

Build the [terminal image](CONTAINER.md) from the same Degraded filesystem.
Set `CONTAINER_IMAGE` to the versioned tag under `acastiglia/linux400`
and `OUTPUT_DIR` to `$WORK/container`. Reserve both local tags for this test.
On an isolated test engine, first exercise the local version tag. Export
both tags together and preserve the original image ID and archive digest.
Use a fresh engine or ensure that local tags can be replaced safely before
loading. The tests use disposable Compose projects and erase their own
volumes. They do not require a registry login.

```sh
set -euo pipefail
set -o noclobber
umask 077
VERSION=$(python3 -IB scripts/build/release_version.py)
IMAGE=acastiglia/linux400
FOLDER="$WORK/container"
ARCHIVE="$FOLDER/linux400-$VERSION-ssh-amd64.docker.tar.gz"
IMAGE_ID=$(docker image inspect --format '{{.Id}}' "$IMAGE:$VERSION")
L400_CONTAINER_TEST_IMAGE="$IMAGE:$VERSION" L400_CONTAINER_TEST_RECEIPT="$FOLDER/built.json" \
  python3 -IB scripts/test/test_container_ssh.py -v
python3 -IB scripts/build/container_security.py --image "$IMAGE:$VERSION" --output "$FOLDER/scout"
docker image tag "$IMAGE:$VERSION" "$IMAGE:preview"
docker image save "$IMAGE:$VERSION" "$IMAGE:preview" | gzip -n > "$ARCHIVE"
ARCHIVE_SHA=$(sha256sum < "$ARCHIVE" | cut -d ' ' -f1)
python3 -IB scripts/build/verify_terminal_archive.py --archive "$ARCHIVE" \
  --sha256 "$ARCHIVE_SHA" --image-id "$IMAGE_ID" --source-commit "$COMMIT" --version "$VERSION"
docker image load --input "$ARCHIVE"
L400_CONTAINER_TEST_IMAGE="$IMAGE:preview" L400_CONTAINER_TEST_RECEIPT="$FOLDER/reloaded.json" \
  L400_CONTAINER_TEST_ARCHIVE_SHA256="$ARCHIVE_SHA" python3 -IB scripts/test/test_container_ssh.py -v
```

Supply the recorded Git revision, separate ISO digests, matching
[audit and digest](DEPENDENCIES.md) and a new private output directory.
The builder replays the live and installation evidence, compares the
image identities and test sources and checks the copies against the pins.

```sh
python3 -IB scripts/build/private_preview.py --workspace "$WORK" --output "$OUTPUT" \
  --source-commit "$COMMIT" --full-sha256 "$FULL_SHA" --degraded-sha256 "$DEGRADED_SHA" \
  --image-id "$IMAGE_ID" --archive-sha256 "$ARCHIVE_SHA" \
  --dependencies "$AUDIT" --dependencies-sha256 "$AUDIT_SHA"
```

Keep the printed digest separately. Open `index.html` locally and check
`SHA256SUMS` before use. The folder includes both ISOs, the SSH image,
component inventories, setup instructions and an empty operator worksheet.
No private test logs or credentials are included. A preview cannot establish
reference capacity, independent acceptance, licensing or publication approval.

## Prepare the package

1. Preserve the tested installations and original evidence directories
   (`$FULL` and `$DEGRADED`). Complete the [qualification record](plan/gates/Acceptance.md).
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

Use a Linux host with Python 3.11 or later, `/proc` and Ed25519 support in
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
Internet access. Downloads from `maese-com-ar/linux400-releases` are
anonymous by default. Publication requires a private token. Keep policy
and digest checks in place for both modes.
[Encrypted backup transfer](BACKUP_RESTORE.md#encrypted-backup-transfer)
uses the second tool alone. Provision station policies, certificates and
identities independently.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
