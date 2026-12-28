# Technical library publication

**Waimanu Linux® distribution**

The [release channels](publication.md) publish a website edition only after
a verified tag. The version menu retains the newest alpha, the newest
beta and every production edition. The root selects the highest production
version when available, then beta, then alpha.

The [public library](https://waimanu.maese.com.ar/) has ten operating
manuals and an alphabetical reference. Only reviewed user documentation
and the catalog fields extracted by the [Rust probe](../../web/catalog.rs)
belong in the site. Keep build evidence, credentials, deployment files,
internal guides and application source outside the output directory.

## Reproduce the site

Use the pinned stable Rust toolchain, Python 3.11 or newer and a private
wheel directory. Run from the repository root with a fresh `OUT`.

```sh
python3 -m pip install --require-hashes --only-binary=:all: --target "$OUT/wheels" -r web/requirements.txt
export WAIMANU_PYTHON="$OUT/wheels"
python3 -IB web/build.py "$OUT/site" --archive "$OUT/site.tar"
python3 -IB web/test_library.py "$OUT/site.tar"
python3 -IB -m http.server --bind 127.0.0.1 --directory "$OUT/site" 8080
```

Use the [source map](../../web/library.py) to review excerpts in context.
Review the complete rendered manual after changing a selected section or
the catalog. Compare the job metadata, command examples and limits with
`DSPCMD`. Review the resulting UTF-8 text digests individually in
[reviewed.json](../../web/reviewed.json) before committing new values.
A changed command count also requires updates to the reference tests and
publisher validation. Verify document titles, keyboard navigation, search,
error handling and printing on desktop and mobile. The archive is stable
across output locations and excludes local timestamps and ownership.

While the local server is running, use the Playwright CLI in a separate
terminal to check all command names and manual codes on a narrow screen.
Each exact match must appear first, including WL-1000 and WL-10000.

```sh
playwright-cli open http://127.0.0.1:8080/
playwright-cli run-code "$(cat web/test_search.js)"
playwright-cli close
```

## Provision Oracle

The root-owned launcher verifies the offline workflow, driver, locks,
builder requirements and both publication programs against the reviewed
platform manifest. Supply the matching vendored crates and pinned wheel
trees. Install the two [builder requirements](../../web/requirements.txt)
in the launcher’s read-only `site-py-4.4.0` directory. Install the
[publisher wheel](../../web/oracle/requirements.txt) in
`/opt/waimanu/relay-py` with the system cryptography provider. Verify
upstream package hashes before staging. Only the publisher needs PyJWT.

1. Create a non-login `waimanu-web` system account. Give it the dedicated
   `/srv/waimanu` directory and its `releases` subdirectory. For initial
   provisioning point `current` at `releases/maintenance` with a readable
   `index.html` and a `maintenance` marker. The internal probe reads the
   index while public requests receive 503.
2. Review the node, network policy and image digest in the
   [K3s manifest](../../web/oracle/k3s.yaml). Apply it and verify both
   replicas, the bound volume and the `library` ClusterIP. The two pods
   share one node and one read-only volume. This covers a pod restart.
   A node outage requires restoring the service on another host.
3. Keep HTTP validation at `/var/www/waimanu-acme`. Issue the certificate
   for `waimanu.maese.com.ar` with Certbot webroot validation. Enable the
   renewal timer and reload Nginx after successful validation of its config.
   Substitute the assigned service IP for `@CLUSTER_IP@` in the
   [edge configuration](../../web/oracle/edge.conf.in). Back up the active
   site, run `nginx -t` and reload. Recheck the proxy after service recreation.
   Verify the origin certificate independently and use Full (strict) for
   this hostname in Cloudflare. Avoid changing unrelated hostnames.
4. Install the [publisher](../../web/oracle/publish.py) as a root-owned
   file under `/opt/waimanu`. Keep the web root writable only by the
   dedicated web account. The Actions runner has no web root or cluster access.

## Deploy and recover

The [assembler](../../scripts/ci/site_release.py) keeps the verified source
archive for each edition. It validates the previous inventory before staging
a new `versions.json`, scoped navigation, canonical URLs and sitemaps.
The combined archive currently has a 48 MiB limit. Expand the backing
storage and review the limit before reaching it. Never discard a production
edition to fit the current capacity.

After the signed tag job succeeds, the station passes the archive, digest,
commit and current link to the operator-only installer over SSH. The
installer checks the previous and current inventory and refuses stale
updates, altered versions or a missing production edition.

The publisher stages a new tree, changes the relative `current` link
atomically and checks the HTTPS origin, command page, sitemap, search
index and 404 response. A failed check restores the prior link. After
two successful releases the operator can use the following command to
switch to the previous checked tree. Verify the origin and the public URL
after rollback. The initial maintenance page is excluded from this action.

```sh
sudo -u waimanu-web python3 -IB /opt/waimanu/publish.py --rollback
```

## Search verification

Use the HTTPS URL-prefix property for the canonical host. Prefer an existing
verified domain where available. For HTML verification, store only the
public `google-site-verification` and `msvalidate.01` content values as
a JSON object in `/etc/waimanu-web/verification.json`. Require root
ownership and publisher read access. The publisher inserts the allowlisted
tags into the home page on deployment. Never place session tokens in this file.
Verify ownership in both consoles and submit
[the sitemap](https://waimanu.maese.com.ar/sitemap.xml) to each. Check the
reported fetch status and inspect the canonical page. A public sitemap or
a successful HTTP response cannot establish account ownership or indexing.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
