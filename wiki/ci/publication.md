# Release channels

**Waimanu Linux® distribution**

Use [GitHub Releases](https://github.com/maese-com-ar/linux400/releases)
for installation media, checksums, the SSH guide and maintenance packages.
Get the image from [Docker Hub](https://hub.docker.com/r/acastiglia/linux400).
Select a manual edition in the [technical library](https://waimanu.maese.com.ar/).

| Merge destination | Channel | Git tag | Docker aliases | Published history |
| --- | --- | --- | --- | --- |
| `develop` | Alpha | `vX.Y.Z-alfa.N` | `alfa`, `preview` | Most recent alpha |
| `testing` | Beta | `vX.Y.Z-beta.N` | `beta` | Most recent beta |
| `main` | Production | `vX.Y.Z` or `vX.Y.Z-ga` | `latest` | Every production version |

The numeric version comes from the [package manifest](../../libl400/Cargo.toml).
Increase it before preparing the next production release. A serial starts at
one or the configured channel floor and increases for each release of that
channel. The two GA spellings identify a single version. Docker version tags
omit the leading `v` and the optional GA suffix. Pin the digest for deployments.

## Prepare the release

1. Review a pull request from the designated work branch into `develop`,
   from `develop` into `testing` or from `testing` into `main`. Use a signed
   merge commit with both parents. Only the authorized owner can merge.
2. The [channel workflow](../../.github/workflows/channels.yml) checks the
   protected branch, actor, merge and source revision on a one-job Oracle
   ARM64 runner. The branch job has read access and requests a tag.
3. The [station coordinator](../../scripts/ci/release_pipeline.py) checks
   that request, runs isolated qualification and builds the two x86_64 ISO
   images and SSH archive from the same revision. Installation, recovery,
   multiuser access, layer checks, Scout, source notices and checksums must
   pass before signing. Each public file is limited to 2,000,000,000 bytes.
4. The station signs a tag binding the exact commit and the SHA-256 of
   the artifact receipt. The signing key stays on the station. Tag creation
   uses the authorized Git identity so that GitHub emits a tag push event.

## Publish and check

Only a new protected tag starts the publishing job. A second Oracle runner
checks the signed object, branch tip, channel, package inventory and hashes.
It uploads to a draft using the repository workflow token, verifies the
GitHub asset digests, publishes the Docker image by digest and makes the
release public. Only this job receives Docker Hub credentials. It uses a
read-only package mount and never needs a host Docker socket.

The coordinator confirms the runner result and installs the corresponding
[versioned library](web.md). It verifies public downloads and preserves
an independent backup before retiring the preceding preview of the same
channel. A failed verification stops retirement. Production versions,
unrelated tags and [signed PTFs](../PTF_FORMAT.md) remain separate.
Use the current station tools when fetching PTFs. Older downloads used a
retired repository endpoint.

## Operate the station

Run the coordinator from a reviewed installation on the signing host
with a private state directory, the dedicated Oracle SSH alias and the
site's verified Python packages. The station supplies local `qualify`,
`build` and `resume` commands for its KVM hardware, offline caches and
release evidence. Never put credentials or VM images in Git.

```sh
python3 -IB scripts/ci/release_pipeline.py --repo "$CHECKOUT" \
  --state "$STATE" --station "$STATION" --oracle "$ORACLE"
```

A timer polls for trusted queued runs. The coordinator serializes release
work, stores progress by commit and refuses changes to the reviewed runner
code. After a failure, inspect the job and persisted evidence before
resuming. A changed release must use a new version. Preserve the original
signed tag and checksums. Keep the current and previous site trees for
rollback.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
