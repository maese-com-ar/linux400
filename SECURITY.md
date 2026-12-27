# Security policy

**Waimanu Linux® distribution**

## Report a vulnerability privately

Use [Report a vulnerability](https://github.com/maese-com-ar/linux400/security/advisories/new)
on the source repository. Keep sensitive findings out of discussions, pull
requests and public forks. If the form is unavailable, use the public contact
on [the maintainer’s profile](https://github.com/andrescastiglia) to request
a private channel without disclosing the finding.

Include the affected release or commit, profile, installation method and
security impact. Describe what access was required, what you expected
and what happened. Share a minimal example using disposable test data.
Redact credentials, private keys, recovery secrets, hostnames and personal
information. Never attach a system backup, disk image or production database.

Continue the conversation in the private report so the maintainer can
confirm the issue and coordinate a fix and disclosure.

## Versions and updates

This distribution is experimental. Start an evaluation with the newest
[prerelease](https://github.com/maese-com-ar/linux400-releases/releases).
Earlier alphas have no guaranteed backports. A published image or a checksum
does not establish that a version is safe to deploy.

The alpha.1 images contain older recovery tools. Use a newer ISO for recovery.
Check the release checksums before installing and pin container deployments
by digest. The `preview` tag changes over time. For signed maintenance
packages, follow the [PTF verification instructions](docs/PTF_FORMAT.md).

For ordinary installation or usage questions, see [Support](SUPPORT.md).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
