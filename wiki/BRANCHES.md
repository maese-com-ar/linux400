# Branch and recovery policy

**Waimanu Linux® distribution**

`develop` is the integration branch. `testing` and `main` are the other
permanent branches. Keep all three. Use at most one additional remote
branch for the single active pull request. Reuse its existing branch.
Local archival references and backup bundles stay local.

## Before a remote change

Check the active [repository instructions](../AGENTS.md) and the explicit
authorization for this operation. Inspect live branch tips, tracking,
open pull requests, worktrees, concurrent edits and the workflows at the
relevant commits. A cached reference can be stale. Stop on a permission
denial. Never change security settings or consumption limits to publish.

This policy grants no permission to push, promote, retarget, merge, tag,
publish a release, deploy, reset a permanent branch or dispatch branch
protection workflows. Check the [workflow triggers](ci/Continuous-Integration.md) first.

## Preserve local work

A bundle preserves committed history. Review uncommitted changes separately.
Choose a new path on private storage and a new verification directory.

```sh
umask 077
branch=$(git branch --show-current)
git status --short --branch
git bundle create "$BUNDLE" "refs/heads/$branch"
git bundle verify "$BUNDLE"
sha256sum "$BUNDLE" > "$BUNDLE.sha256"
git clone --bare "$BUNDLE" "$VERIFY"
git -C "$VERIFY" fsck --full
test "$(git -C "$VERIFY" rev-parse "$branch")" = "$(git rev-parse HEAD)"
```

For an independent recovery, check the stored SHA-256 with `sha256sum -c`
and clone the bundle into a fresh directory with `git clone --branch "$branch"
"$BUNDLE" "$DESTINATION"`. Compare the recovered tip to the recorded SHA.

Before retiring any obsolete remote ref, establish that its commits survive,
no open pull request uses it and the complete backup can be restored. Record
the original tip and recovery instructions. Obtain explicit authorization for
any irreversible loss. Preserve the earlier local bundles.

The retired local-recovery branch ended at
`8d6f19aba5d9be19f94f6e07edd276c061a7e49f`. The original ref map and recovery
record are in the [previous documentation snapshot](plan/history.md).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
