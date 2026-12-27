# Distribution inputs

**Waimanu Linux® distribution**

Original Linux/400 code uses the [Apache License 2.0](../LICENSE).
All 21 local Rust packages declare `Apache-2.0`. Keep the [project notice](../NOTICE)
and the complete [upstream license text](https://www.apache.org/licenses/LICENSE-2.0.txt)
with every distribution. Third-party packages retain their own terms
and attribution notices.

## Prepare release archives

Use the clean checkout, both profile directories, the verified signed
APK cache and the directory of original `.crate` archives used for the
release. Set `SOURCE_CACHE` to a separate trusted directory. Start with
a new destination per build. The optional `--fetch` flag fills missing
third-party files from pinned upstream sources. By default the
[builder](../scripts/build/distribution_notices.py) works offline.

```sh
python3 -IB scripts/build/distribution_notices.py \
  --workspace "$WORK" --source-commit "$COMMIT" \
  --full-sha256 "$FULL_SHA" --degraded-sha256 "$DEGRADED_SHA" \
  --apk-cache "$L400_APK_CACHE" --crates-cache "$CRATES" \
  --cache "$SOURCE_CACHE" --output "$NOTICES"
```

Keep both printed SHA-256 values outside the output directory. Check the
staged and downloaded files against them. Each ZIP contains a separate
`SHA256SUMS` and the same `identity.json` binding the Git revision,
version, media and component inventories. Extract each into its own
directory. Run `sha256sum --check --strict SHA256SUMS` there.

- `linux400-<version>-notices.zip` contains the project texts,
  `inputs.json`, and deduplicated notices. The index relates packages to
  their original notices, pinned recipes, upstream archives and build roles.
  The Cargo inventory includes optional and build dependencies.
- `linux400-<version>-sources.zip` contains the upstream crate archives,
  Alpine packaging trees with patches, external source files, Go inputs for
  the two ISO-only `age` executables, Rust sources and Ubuntu GRUB source packages.
  The empty firmware metapackage has no firmware payload. Local project
  sources, package caches and arbitrary workspace files are excluded.

## Review changes

Update the [source pins](../scripts/build/distribution_sources.json)
when the inventories change. Match Alpine recipes to the exact aports
repository, origin, version and commit. Check each distfile against the
recipe's SHA-512 without executing the recipe. Check supplemental crate
notices against the upstream revision for the locked archive. Compare Go
modules with the release executable's module records and `go.sum`, Rust
with the packaged SDK and upstream source checksum, and GRUB source files
with the signed Ubuntu source index.

Review package-specific files and embedded headers in the source archives
as well as the extracted notices. Confirm the sources and build instructions
match the binaries, including modifications, and remain available to users
of both the media and container. Inventory validation alone cannot grant
approval. See the [handover procedure](HANDOVER.md).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
