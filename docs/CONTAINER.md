# Linux/400 over SSH in Docker

Use the [Compose file](../compose.yaml) on a Linux x86_64 host with Docker
Engine, Compose v2, OpenSSH and storage supporting user extended attributes.
This image runs the Degraded profile. It shares the host kernel. The Full
kernel policy, ZFS installation, disk recovery and system upgrades require
the installation media.

## Build or select an image

The preview tag is a distribution target. Until it has been published,
build locally from a validated, fresh Degraded root filesystem. Use the same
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
uncompressed tar with paths relative to the image root. For an offline
preview, verify the supplied `SHA256SUMS` and load the image with
`docker image load --input "$IMAGE_ARCHIVE"` before starting Compose.

The integration test uses temporary keys and a private Compose project. It
checks two simultaneous terminal sizes, rejection of remote commands, wrong
keys and administrative logins, restart, container replacement and persistent
database, library and host key. It removes only its own project and volumes.
The default builder mode remains a local runtime without SSH.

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
The session opens the main menu directly. Try `WRKACTJOB`, return with F12
and use `SIGNOFF` to close the connection. Passwords, root, forwarding, file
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
