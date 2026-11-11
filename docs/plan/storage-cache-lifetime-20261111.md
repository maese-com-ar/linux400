# Original storage cache owner 20261111

New local increment from bbe978c238feace98ce493a1ec2f349ac7ddf4bf. The first
storage consumer covered is the actual global sled cache, not all PF/LF/DTAQ
handles. Sixteen tests in service::storage_lifetime_tests are prepared. First candidate
7dc976b compiled and ran13PASS/1FAIL: fixture argument tokenization was wrong
and rejected before the PF constructor. The fixture now uses the real tokenizer.
Standalone relative-key compatibility and bound-alias refusal cases were added;
this corrected source is not yet qualified.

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
