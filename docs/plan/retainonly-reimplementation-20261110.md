# RetainOnly reimplementation and local qualification 20261110

This is a new reimplementation from published commit
987dca22dfe34b81f8ece5c342d1d52db66a4148. It does not restore the missing November
workspace, commits or private dependency graph. The original/reference checkouts
remain intact. The old Toolchain execution on4bb1f7e and session34867 remains
uncertain and untouched. Its results and the historical82PASS are not reused.

The Rust source qualified here is bdd91ce27635961fa137638ebfb8b555c4884d71.
Later documentation-only consolidation does not claim a new code execution.

## Contract and observed coverage

| Boundary | Published behaviour | New behaviour and evidence | Remaining gate |
| --- | --- | --- | --- |
| Ordinary Session Drop | Could evict sled cache and recursively remove namespace | Removes neither namespace nor cache; tests observe namespace/QTEMP/file dev/ino and bytes, actual writer snapshots, unwind and a real cached sled backend | Original lifetime authority, all consumers and controlled closure |
| Startup catalogue | Replayed pending intents and discarded temporary/staging entries | Under the original root lock, validates existing directories and refuses any pending/staging entry before socket probing/removal or managers; fresh empty admission initializes required directories | Atomicity against non-cooperating external namespace changes |
| Refusal side effects | Socket could be removed before finding retained intent | Stale socket inode and original intent survive refusal; manager/catalogue directories stay absent | Opening/creating .runtime.lock remains an explicitly permitted effect |
| SQL startup/Job Drop | Automatically reconciled/deleted temporary objects and roles | Automatic cleanup calls and private implementation removed; local connection teardown remains | No real SQL, backend-exit, rollback or durability acceptance in this gate |
| Read-only audit | Imports shared bounded-input constant | MAX_RECOVERY_BYTES remains available in production after typecheck found an erroneous cfg(test) gate | No replay or repair authority gained |
| Explicit catalogue commands | Authenticated operations can mutate/delete selected objects | Existing Service::run, DLTOBJ and commit/resume/Action::Remove paths remain in source, outside this execution | RetainOnly is this phase's execution restriction, not a global API delete ban |
| Lifecycle | Retained/interrupted candidate paths | No change or new terminal acceptance | Ended, destructive retirement and normal wire remain closed |

The former filesystem::recover routine/readers remain cfg(test) legacy helpers.
Product startup calls initialize_retaining. Selected old fixtures initialize
empty fresh catalogues through that helper; this is not product replay/recovery
acceptance. All runtime/storage test roots in this operation were new and own.
No retained roots, real DB, credentials, native program images or normal runtime
were adopted or executed. No spool/batch worker shutdown was tested. The sled
case uses real internal backend threads; the contention cases use bounded own
lock-holder threads, not a production spool worker lifecycle.

Retained roles/objects/staging can consume space. There is no automatic disposal
fallback. Explicit disposal needs its own authority, lifetime and effect contract.
Session Drop still calls stop_spool_session when a manager exists; that path
hides errors, joins workers without a demonstrated timeout and may persist an
interruption. This gate attaches no such workers and does not certify that path.

## Original lifetime authority design still unimplemented

A future private non-Clone Owner must acquire the original root lock and directory
identity. Only that live owner can issue leases. Configuration, paths, Context,
inodes, hashes, counters or historical receipts cannot mint/import authority.
Constructors, mutators and clones must retain the same original lease until
actual resources are destroyed, including failed-constructor locals. Owner loss
closes admission. Zero counts or a reacquired lock do not authorize retirement.

Existing Session actor/object authority, cancellation and namespace checks remain
necessary. Path pre/post observations are not atomicity against external rename.
Database/Job, Toolchain, Provisioner, ReviewedEmbedding, native images, transport,
writers and raw sled references require connected boundaries. None is inferred
from this first retention gate. Caller delivery remains NotRecorded; external
effects NotAttested; Command close remains unverified; complete Session/global
closure, powerloss, multiUID and daemon/CI acceptance are not claimed.

## Executed selection and exact profile

The final source passed21 distinct tests: all11 cases in
service::retention_reimplementation_tests,2 in service::root_lock::tests,
2 in service::controlled_cleanup_startup_review_tests,3 in
service::catalog_contention_tests and3 in storage::tests. Repeated executions
on prior attempts do not increase that count. No failed/ignored/zero-match run
is accepted as final success.

Actual Rust/Cargo1.99.1 and Clippy0.1.99 were used on x86_64-unknown-linux-gnu.
The real default-feature l400 lib target was built by Cargo with jobs=1,
CARGO_PROFILE_DEV_DEBUG=0, CARGO_PROFILE_TEST_DEBUG=0 and CARGO_INCREMENTAL=0.
One new dedicated target directory was used throughout this operation. It did
not reuse old binary/receipt/private graph data. Real build.rs generated its
RPG input through the versioned frontend and compiled the PRTF C adapter.
No optional external-language/native-image fixture was enabled.

Cargo fetch --locked --target x86_64-unknown-linux-gnu --manifest-path
libl400/Cargo.toml acquired official registry inputs. All locked external
sources are crates.io.267 available crate archives match their Cargo.lock
SHA256 values;29 platform/optional archives remain unnecessary to this selected
graph. Lockfile/pins were not changed. All later checks ran --offline --locked.

For each test module, cargo test -p l400 --lib MODULE -- --test-threads=1
--nocapture passed. cargo check -p l400 --lib and
cargo clippy -p l400 --lib -- -D warnings passed. Rustfmt --edition2024 --check
--config skip_children=true passed on the four changed Rust files, and
git diff --check passed. This is not a full workspace build, staticlib link,
all-target Clippy, complete suite, daemon execution or CI result.

## Preserved failures and corrections

1.80a944f0 compiled but the first test attempt had5PASS/6FAIL: the harness TMPDIR
made socket paths exceed SUN_LEN. Only the harness changed to a fresh short
private directory; assertions and product code were unchanged. Then all21
selected cases passed on that source.
2. Production typecheck of80a944f0 failed E0432 because cfg(test) hid
MAX_RECOVERY_BYTES from the production read-only audit viewer. Commitbdd91ce
restored that shared input bound; production check and all21 cases were rerun.
3. The first Clippy invocation onbdd91ce failed before analysis while selecting
/home/agent/.rustup on a read-only filesystem. The verified installed user-owned
RUSTUP_HOME and explicit1.99.1 toolchain were selected, without changing any
permissions. Clippy then passed. The21 tests were not unnecessarily rerun.

Every original log and phase receipt is retained under the independent
practical-qualification-20261110 evidence directory. Evidence includes argv,
SHA/tree, lock hash, exact test names, binary digest, official checksums, log
bytes/hashes, timings and process-group closure.

## Resources and closed accounts

The earlier source-format account remains closed at0.816384233s, with its
360s/512MiB controls and original receipt untouched. It did not run Rust tests.
The coordinator subsequently authorized this separate practical operation,
explicitly replacing those inherited limits for this operation only. No old
account was reopened or its counters rewritten; the old Toolchain account
remains uncertain.

The new preflight observed31.7GB available disk,16GiB cgroup memory and4 CPUs.
One compiler job, debug/incremental disabled,8GiB disk reserve and2GiB memory
headroom were selected. A1s monitor could terminate only its own process group,
wait up to10s and then kill/wait if necessary. Each command had a30min watchdog;
target growth had a16GiB soft stop. No stop was needed. These sampled controls
are not strict quotas or guarantees against unrelated writers.

Observed minimum free disk31101505536B; sampled cgroup
memory peak2974310400B; sampled target peak
583589888B; final target485560320B.
Commands ended with31213916160B free. Active phase timings
sum to337.115187s. Continuous elapsed wall time
from2026-11-10T21:42:54.552771+00:00 through
2026-11-10T21:52:18.707626+00:00 was564.154855s, including preparation
between phases. All recorded own groups were absent after wait. No backups,
old target outputs, SDK, protected files or retained roots were cleaned.

## Preservation and next gate

Preserve the exact source delta, checksums, receipts and original failures in the
existing recovery Page and its history, retaining the earlier attachment as
historical. Read current source back remotely and reconstruct/verify its tree;
never claim an external backup from a same-filesystem copy alone. A source-tree
package is not the missing November history or proof of an old execution.

Next: implement the original lifetime authority primitive and connect one actual
consumer, then test its ownership/clone/revocation/failure ordering. Do not infer
that this retention gate closes all references, records a delivered result or
permits namespace disposal. No GitHub publication, PR changes, merge, tags,
deploy, security/credential changes or Notion edits were performed here.
