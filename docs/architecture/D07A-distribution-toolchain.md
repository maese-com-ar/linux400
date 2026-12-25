# R09/R13/R15: distribution toolchain verification

Decision, 2026-10-18, following checkpoint4e78d195. The Alpine builder must not
publish a successful rootfs after silently omitting mandatory runtime packages.
Its preflight now requires apk and chroot before building/downloading anything
or replacing an earlier rootfs. The userspace input check covers every binary
that rootfs installs, the profile, runtime archive, C header and COBOL copybook;
a successful but incomplete userspace build fails before replacing rootfs.

The package request includes gnucobol alongside gcc, musl-dev, Python and the
existing PostgreSQL packages, in the selected stable Alpine repository branch.
There is no edge repository fallback, unsigned-package override, dependency
substitution or host installation. Package update/add failures remain failures.
The already-built l400-pg-backup executable is copied into the rootfs and exposed
through its normal /usr/local/bin alias; this does not run a PostgreSQL backup.
The runtime copybook is installed in both /usr/include and the native
/usr/share/gnucobol/copy directory, preserving the package's other copybooks.

After assembly, chroot executes the installed Python toolchain check. It first
requires executable c400c/cob400c/clc/l400-pg-backup, cc/cobc, libl400.a, the
runtime header and copybook. It runs the native tools, compiles/runs C through
c400c, and compiles/runs COBOL through cob400c with a separately compiled C
object. Both check the current textual result-buffer ABI with an absent result
and an unchanged destination. COBOL also creates/reopens/reads/rewrites indexed
records and preserves packed decimal9007199254740992.03 exactly.

Probe artifacts live in a private temporary directory as the caller. Child
processes have no configured runtime transport or data-root override; existing artifact-only
compiler mode leaves catalog publication out of this probe. No grants, peer
maps, credentials, host devices, namespaces or kernel policy are changed.
Each process has a finite deadline. Nonzero exit, missing output, loader failure
or timeout fails the check and rootfs build. A private JSON report atomically
replaces an older report, including on failure, before success is reported.
The tool reports the actual UID, executable/archive/header hashes and commands.

This is artifact/toolchain validation, not service authentication, record/SQL
integration, installed IPL, persistence/reboot, ARM64 or kernel/full acceptance.
Cross-built binaries must execute in the builder's already-supported execution
environment; the check never installs emulation or skips itself by architecture.
Existing authenticated service compilation probes remain separate regressions.

GNU's official current release page reports GnuCOBOL3.2. Alpine's accessible
edge package page reports3.2-r0 with gcc/gmp-dev/musl-dev/libcob4 dependencies;
this establishes the package name, not availability in Alpine3.24. The stable
3.24 x86_64/aarch64 metadata pages were inaccessible during this increment.
The earlier CDN CONNECT403 is preserved as historical evidence; it is not
attributed to a current quota. No mirror, credential or repository change is
used to bypass it. Complete native Alpine package installation and the rootfs
chroot check require their own real execution evidence.

Sources: [GNU release](https://gnucobol.sourceforge.io/),
[Alpine package metadata](https://pkgs.alpinelinux.org/package/edge/community/x86_64/gnucobol).

Run the installed check with defaults, or point it explicitly at a staged native
toolchain for an artifact-only regression:

```sh
python3 scripts/runtime/l400_toolchain_check.py \
  --bin-dir target/debug --library-dir target/debug \
  --include-dir libl400/include --evidence output/validation/toolchain.json
```

COBC and the existing COB_* variables may describe a private development
toolchain. Such a result is explicitly not proof of an Alpine package install.
Synthetic apk/controller failure tests do not certify package availability.
