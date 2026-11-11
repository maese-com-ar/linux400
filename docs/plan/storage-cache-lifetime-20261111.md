# Original storage cache owner 20261111

New local increment from bbe978c238feace98ce493a1ec2f349ac7ddf4bf. The first
storage consumer covered is the actual global sled cache, not all PF/LF/DTAQ
handles. Qualified Rust source:573f7a89baa5e0e649e28c4669497a9c56dd1c80. The subsequent
checkpoint changes documentation only. The first candidate7dc976b compiled and
ran13PASS/1FAIL because the fixture sent two CL parameters as one token; it now
uses the production tokenizer. That failure remains preserved and is not a
product race or a relaxed parser. Static review also corrected standalone relative
cache keys, with a dedicated regression and canonical bound-alias test.

Session command dispatch and the outer resource dispatcher issue a dynamically
scoped original lease; ExecutionContext, path, UID and serialized data cannot
mint one. The scope restores its previous authority on return and unwind.
Cache constructors capture that issued lease, validate the original root/lock
before and after waiting for the cache mutex, and keep it after the backend and
its original directory descriptor. Cache hits require the identical original
Arc and descriptor identity. Entries opened standalone cannot be adopted by a
Session, nor can a bound entry be accessed through the standalone API. Standalone
non-Service callers remain supported for entries they create themselves.

A Session operation can therefore leave an original global cache owner alive
past Session and Service destruction. New admission fails after owner revocation,
while the actual root lock remains retained until explicit cache closure. Local
fixture cleanup closes only its own cache, after its Db references are dropped.
Session Drop does not flush, evict or delete a cache/namespace.

Observations are not atomic with IO or external path changes. A leased cache
entry does not count or wrap raw Db/Tree clones already returned. Those values
can still be used without the new admission check; explicit cache eviction cannot
prove all backend references are gone. PF/LF/DTAQ handles, managers constructed
outside command scope, cross-thread work lacking explicit scope and full global
closure remain pending. No destructive path or Ended transition is enabled.
RetainOnly is the phase restriction, not a new ban on every explicit public API.

Next gates: attach original leases to escaping product handles, account for cache
closure with outstanding references and then remaining global managers. No SQL,
real workers, native compiler, normal wire or lifecycle acceptance is claimed.

Publication: PR17 is draft/open at987dca22dfe34b81f8ece5c342d1d52db66a4148,
verified through the allowed PR metadata endpoint. Twelve local commits existed
before this increment. Earlier publication grants were specific historical
blocks; subsequent reimplementation instructions explicitly withheld push.
The conditional Andrex migration request does not apply to this Cloud checkout.
No current publication grant resolving that restriction was found; no push or
PR metadata mutation is attempted. The denied branches/develop read is not used.

## Local qualification and cleanup

65 distinct tests passed on573f7a89:16 new cache cases and49 directly affected
regressions (14 Session,1 cursor empty-scan guard,10 Toolchain lifetime,
11 retention,2 root lock,2 controlled startup,3 catalog contention,3 storage,
1 Toolchain configuration and2 PF/LF standalone cases). No repeated test is added
to this count. The real CRTPF command exercises Session admission into the actual
PF/sled cache. Other cases cover surviving global references, scope absence,
foreign origin, original/root/lock and backend directory changes, cancellation,
constructor failure, thread transfer, concurrency and unwind restoration.

Real Cargo --offline --locked -p l400 --lib used default features, Rust1.99.1,
jobs1, debug0 and incremental off. All267 available locked archives matched
Cargo.lock checksums; no dependency pin/lock/configuration was changed. A cold
private target compiled the production graph without stubs. Production cargo
check and Clippy --lib -- -D warnings, changed-source rustfmt and git diff --check
passed. This is not all-target/workspace/staticlib/release/daemon/CI acceptance.

The failed first phase closed in96.335231s and the final phase in117.800603s:
214.135834s accumulated active commands, not one continuous wall window. The
largest sampled cgroup memory was2656382976B, target490795008B; free disk never
fell below31165702144B. Every recorded own process group was waited and absent.
Resource monitoring was sampled with8GiB disk reserve and2GiB memory headroom,
not a claimed hard quota. Historical accounts and4bb1f7e remain untouched.

After closure, the new target alone was inventoried and removed by cargo clean:
1696 files,486203392B allocated. Actual free disk increased31208550400 to
31675445248B, physically466894848B. SDK, dependency cache, all three source/Git
checkouts, compact receipts and independently verified source backups remain.
No previously denied fd/maps inspection or permission change was attempted.
Raw logs can be removed after exact external preservation; final command/result,
selected test names, source and test-binary hashes remain in the compact receipt.

Independent read-only review of this exact cache delta573f7a89 subsequently
returned scoped LGTM. It did not rerun tests or issue a formal PR approval. See
[the subsequent PF gate](pf-handle-lifetime-20261111.md) for the review closure;
review of the prior Session delta was not reused for this code.
The next functional gate is original authority retained by escaping product
PF/LF/DTAQ handles, with honest treatment of cache eviction and raw references.
Complete global closure, delivery and external effects remain unqualified.
