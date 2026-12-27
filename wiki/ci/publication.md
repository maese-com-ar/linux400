# Alpha publication

**Waimanu Linux® distribution**

Use the [Oracle CI checks](Runner-qualification.md) for each approved change
and promotion. Record the merged `main` SHA and use a clean checkout of
that exact revision for the x86_64 builds. Follow the
[branch policy](../BRANCHES.md) for remote changes.

Preserve all previous release assets, checksums, tags, advisories and
versioned Docker digests, including those for `0.3.0-alpha.2`. Only
`preview` moves to the new release. Retain the security warning for
`0.3.0-alpha.1` wherever that version is distributed.
Check the [technical library](web.md) on the approved main revision.

## Prepare the release

1. Build and verify Full and Degraded media plus the SSH container from
   the same revision. Prepare the [evaluation directory](../HANDOVER.md#private-evaluation)
   and verify its `SHA256SUMS` against the saved digest. Retain the original
   records outside the publication area.
2. Review both archives from the [notice builder](../../scripts/build/distribution_notices.py).
   Keep only `linux400-0.3.0-alpha.3-notices.zip` and
   `linux400-0.3.0-alpha.3-sources.zip` under `NOTICES`. Check their digests
   independently and review redistributable contents before upload.
3. Set `TOOLS` to the matching Degraded user-space binary directory.
   The station needs Python 3.11 or newer, `xorriso` and `unsquashfs`.
   The generator compares the PTF client with a fresh build and checks
   the validator against the copy in the ISO.
4. Require Docker Scout evidence for the exact local image ID. Preserve the
   complete SARIF report and receipt. The [container gate](../../scripts/build/container_security.py)
   checks Go and recovery package findings and rejects any such vulnerability.
   The preview gate inspects every exported layer, including the package database.
   Assess any unrelated findings separately. Publish only
   `acastiglia/linux400:0.3.0-alpha.3` and `acastiglia/linux400:preview`
   when authorized. Verify both registry tags resolve to the same
   manifest digest. Pull by digest and check the image ID and SSH
   login. Supply the registry digest as `DOCKER_DIGEST`.

## Stage an isolated publication

Choose a new destination with an existing parent on a Linux filesystem.
The [generator](../../scripts/build/public_alpha.py) reads local files
without registry credentials. It creates the destination only after
verification. Preserve the source and staging inputs separately.

```sh
umask 077
python3 -IB scripts/build/public_alpha.py \
  --preview "$PREVIEW" --source-commit "$SOURCE_COMMIT" \
  --docker-digest "$DOCKER_DIGEST" --tools "$TOOLS" \
  --notices "$NOTICES" --output "$OUTPUT"
(cd "$OUTPUT/assets" && sha256sum --check --strict SHA256SUMS)
```

Review the two output directories independently.

- `repository` contains the generated English README, `GUIDE.md`, `manifest.json`, `LICENSE`, `NOTICE`,
  `waimanu-linux.svg`, [sponsorship guide](../../SPONSORSHIP.md) and `.github/FUNDING.yml`.
  At release time, compare the web guide with the copy in `assets`.
  Keep later editorial changes on the web and retain the original release bytes.
  Preserve the hidden directory and check the recipient against the guide.
  Compare the source revision, image identity, registry
  digest, release tag and asset hashes with the trusted records.
- `assets` contains the two ISO files, Compose file, PTF client and
  validator, both ZIP files, guide and checksum list. Each file is
  limited to 2,000,000,000 bytes. Keep the Docker save archive, QA
  reports, deployment keys and source checkout off the public repository.

## Publish and check

Commit only the contents of `repository` to the public
[distribution repository](https://github.com/maese-com-ar/linux400-releases).
Use that public commit for the tag `release/0.3.0-alpha.3`. Create one
draft prerelease and upload exactly the contents of `assets`. Refuse
conflicting tags and unexpected files. Compare downloaded bytes with
the reviewed manifest before publishing. Check the public release,
both ISO links, checksums and container instructions without credentials.
Stop on any discrepancy and preserve the failed attempt for review.

Keep [signed PTFs](../PTF_FORMAT.md#github-releases) on separate release
tags. The initial maintenance level is `0.3.0`. Never create a placeholder
PTF or use a moving release alias to select an update.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
