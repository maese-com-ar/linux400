# Contributing

**Waimanu Linux® distribution**

Anyone can read, clone and fork this repository. Use a fork for experiments.
Only repository collaborators can open pull requests here. The owner controls
updates to branches and tags. A fork does not grant write access to this project.

## Before writing code

1. Read the [code of conduct](CODE_OF_CONDUCT.md). For a suspected security
   problem, follow the [private reporting policy](SECURITY.md).
2. Search [Discussions](https://github.com/maese-com-ar/linux400/discussions).
   Use a discussion for a reproducible problem, an accessibility barrier or
   a proposed change. Issues are closed. Include the version, profile,
   expected behavior and a small example with invented data.
3. For changes to the upstream project, agree on the scope with the
   maintainer. Check the [current implementation](wiki/PROJECT.md) and
   [development guide](wiki/DEVELOPMENT.md) before changing a command.

## Test locally

Start from a current checkout of `develop`. Use the pinned Rust toolchain.
For a small user-space change, run the relevant package tests and check
the terminal and documentation from the repository root.

```sh
cargo fmt --all --check
cargo test --locked -p l400
cargo test --locked -p '*-tui'
python3 -B scripts/dev/check_documentation.py
```

For a console change, test keyboard navigation and the error path at
80×24 and 132×27. For a storage change, use disposable data and check
the recovery path. Record any unavailable system services or hardware.
Use a disposable VM for installer tests. Formatting the target destroys its data.

## Submit a change

Collaborators should coordinate the single active pull request with the
maintainer under the [branch policy](wiki/BRANCHES.md). Target `develop`
for new work. The maintainer handles promotion to `testing` and `main`.
Opening a pull request does not run the project’s build infrastructure.

Keep the change focused. Write user-facing text and documentation in English.
Include the commands you ran, outcomes, untested paths and any impact on
existing data. Replace real names, addresses and secrets in examples.
Submit only material you can contribute under the [project license](LICENSE)
and preserve [third-party notices](NOTICE).

## Other ways to contribute

You can also help equip the [SLS and DAX research lab](SPONSORSHIP.md)
through [GitHub Sponsors](https://github.com/sponsors/andrescastiglia)
or [Patreon](https://patreon.maese.com.ar). Sponsorship is optional.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
