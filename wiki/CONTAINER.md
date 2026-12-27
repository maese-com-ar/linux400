# SSH access in Docker

**Waimanu Linux® distribution**

Use the [Compose file](../compose.yaml) on a Linux x86_64 host with Docker
Engine, Compose v2, OpenSSH and storage supporting user extended attributes.
This image runs the Degraded profile. It shares the host kernel. The Full
kernel policy, ZFS installation, disk recovery and system upgrades require
the installation media. Both media profiles and the SSH container ship
the project license and notice in `/usr/share/doc/linux400`.

The SSH container omits `age` and `age-keygen` in every layer. Use the
matching ISO for offline disk recovery. Never install a rescue package
in the container or copy an older ISO root tree into an image.

## Build or select an image

Use the versioned tag from [Docker Hub](https://hub.docker.com/r/acastiglia/linux400).
Compare the digest with the [distribution manifest](https://github.com/maese-com-ar/linux400-releases).
The `preview` alias can change. For a local build start from a
validated, fresh Degraded root filesystem. Use the same
checkout for the media and container. Use a fresh output directory outside
the clean checkout. Set `STAGE` to its Degraded `rootfs-build` tree.
The builder preserves numeric root ownership and the packaged helper mode,
then checks the toolchain manifest against the frozen archive. The optional
revision label must match both Git and the packaged RPG toolchain.
Keep mounts, existing user data and credentials outside the stage.

```sh
export L400_IMAGE=linux400:local-preview
CONTAINER_MODE=terminal CONTAINER_IMAGE="$L400_IMAGE" \
  OUTPUT_DIR="$OUTPUT" ROOTFS_DIR="$STAGE" \
  L400_CONTAINER_REVISION="$(git rev-parse HEAD)" \
  bash scripts/build/build_container.sh
L400_CONTAINER_TEST_IMAGE="$L400_IMAGE" python3 -IB scripts/test/test_container_ssh.py
```

A numeric-owner archive is also accepted through `ROOTFS_ARCHIVE`. Use
uncompressed tar with paths relative to the image root.

The integration test uses temporary keys and a private Compose project. Two
operators use 80×24 and 132×27 terminals. Each checks command prompts,
diagnostic help, operator and recovery menus, queue views, member selection
and a private `QTEMP` object. Both step through a compiled program and test
loss of debug authority. One recovers from requesting a record lock before
starting commitment control, rejects a stale row edit after another job
writes to that record, selects a UTC commit from a journal receiver and
recovers a separate copy of the first row. Signing off one operator must
preserve the other's session and retire only the first job's private data.
After restart, key rotation and container replacement the test checks the
database, library, host key, personal menu and live revocation. It also
checks rejection of remote commands, connections without a terminal,
administrative logins, incorrect keys and the retired key. It removes
only the temporary project and its volumes.

### Check the enrollment limit

The [profile test](../scripts/test/test_container_profiles.py) starts a
separate, disposable Compose project on loopback. Supply the trusted local
image tag, image ID, full source commit and a new private evidence path.

```sh
python3 -IB scripts/test/test_container_profiles.py --image "$L400_IMAGE" \
  --image-id "$IMAGE_ID" --source-commit "$COMMIT" --evidence "$QA/profiles.json"
```

The test keeps 32 distinct SSH jobs connected, 16 at each screen size.
Each operator creates `QTEMP/LOCAL` with a different value, opens
`WRKACTJOB` and uses F9 to inspect their own job. The clients then read
their values and sign off in reverse order. The test checks the remaining
job directories after every sign-off and removes the test volumes on exit.
This short exercise measures isolation at the enrollment limit. Use the
[installed workload](plan/gates/System-qualification.md#capacity-and-latency)
for capacity, latency and stability.

### Verify all command prompts

Use the same image and source identifiers as the profile test. Run the
[prompt exercise](../scripts/test/test_container_prompts.py) with the
[command matrix](COMMAND_MATRIX.md) matching the image.

```sh
python3 -IB scripts/test/test_container_prompts.py --image "$L400_IMAGE" \
  --image-id "$IMAGE_ID" --source-commit "$COMMIT" --evidence "$QA/prompts.json"
```

One enrolled account reads `WRKCMD` and `DSPCMD`. At 80×24 and 132×27 it
opens each F4 form, checks F10 and F11 against the field order and defaults,
uses both paging keys when needed and requests F1 help on every field.
F12 returns to the original command and clears the line. The test never
submits a form. A second catalog read must match the first. Execution and
authority checks remain separate.

## Verify an offline preview

See [private evaluation](HANDOVER.md#private-evaluation) for the two
independent SSH exercises and the procedure for packaging both media.

Use the separately recorded checksum of `SHA256SUMS` to check the delivery
before running any supplied tool. Inspect the candidate revision, version,
image ID and archive digest in the verified delivery record. The
[offline checker](../scripts/build/verify_terminal_archive.py) uses Python
3.11 or later. It compares Docker and OCI references, layer contents and
the SSH entry point without connecting to a daemon. It supports the distribution
preview exported by Docker Engine with two uncompressed filesystem layers
inside the gzip archive. It does not authenticate the publisher.

```sh
sha256sum -c SHA256SUMS
python3 -IB "$CHECKER" --archive "$IMAGE_ARCHIVE" --sha256 "$ARCHIVE_SHA256" \
  --image-id "$IMAGE_ID" --source-commit "$SOURCE_COMMIT" --version "$VERSION"
docker image load --input "$IMAGE_ARCHIVE"
```

Loading installs the versioned tag and `acastiglia/linux400:preview` locally.
Review existing tags before loading. Use the Compose file delivered with
the same image.

## Start and sign on

From the repository root, place one Ed25519 **public** key per operator in
a new directory. The file name defines the profile. Use one to ten lowercase
ASCII letters or digits, starting with a letter. Reserve system accounts.
Use a different key for each profile. Never mount your private key or your
entire SSH directory.

```sh
mkdir -m 700 keys
cp ~/.ssh/id_ed25519.pub keys/alice.pub
docker compose up -d --pull never --wait --wait-timeout 120
docker compose logs linux400 | grep 'SSH host key'
ssh -tt -p 2222 alice@127.0.0.1
```

Compare the fingerprint on the trusted host with the first connection prompt.
The session opens the main menu directly. Try `WRKACTJOB`, press F9 to see
your connections, then 5 for details or 10 for a job log. F12 returns to
the previous screen. Use `SIGNOFF` to close the connection. Passwords, root, forwarding, file
transfer and noninteractive commands are disabled. The default port is bound
to loopback. Set `L400_SSH_PORT` to change the host port or `L400_PUBLIC_KEYS`
to select another enrollment directory. Keep the same Compose project name.

## Stop, rotate keys and recover

Use `docker compose stop` to shut down gracefully. The three named volumes
hold the catalog, PostgreSQL cluster and configuration including the private
SSH host key. Keep them together and protect backups of all three. Ordinary
`docker compose down` preserves the data. Adding `--volumes` destroys it.

To rotate a key, stop the service, replace the corresponding public key
without changing its filename, then run the startup command again. The first
boot fixes the list of users and their numeric identities. If the version,
profile list or volume identities change, startup stops. Inspect
`docker compose logs linux400` and recover the matching set. Never reset
individual volumes to work around a partial initialization.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
