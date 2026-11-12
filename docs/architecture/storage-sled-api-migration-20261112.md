# Migrating the finite sled handle API — 2026-11-12

This guide describes the code qualified at dfa7e132dc351ad04eef6ce10e9140b040eabaab
([contract and evidence](../plan/sled-handle-original-lifetime-20261112.md)). These
examples are statically reviewed migration examples, not newly executed tests.
They neither issue an Original capability nor authorize access to a runtime root.
Use an already authenticated internal scope, or a genuinely standalone disposable
store outside runtime scope. A path, UID, copied context or receipt grants nothing.

## Source compatibility and the supported surface

| Previous value or operation | Required migration |
| --- | --- |
| open_sled_db → sled::Db | Infer the type or use l400::storage::SledDb. No cast/conversion back to raw Db. |
| Db::open_tree → sled::Tree | Infer or use l400::storage::SledTree; clones retain the same actual Backend. |
| Tree::iter / scan_prefix → sled::Iter | Infer or use l400::storage::SledIter. Handle each Result row, including next_back. |
| Db/Tree len and is_empty | Propagate Result; do not replace rejection with0/false/true defaults. |
| Db tree_names | Propagate Result<Vec<IVec>>. Inventory ordering across reopen is unspecified. |
| Deref/AsRef/raw transaction/subscriber/future APIs | No equivalent escape is exposed. Inspect the actual use and design a separately reviewed safe operation if needed. |

This is a public Rust source API break. Repository consumers listed below were
inspected/migrated; this does not claim compatibility with unseen external Rust
clients, all Cargo targets, native ABI or a complete downstream ecosystem. No
on-disk schema, dependency pin or wire format migration is implied. Do not restore
unsafe escapes, call sled::open directly, or add fallback/reconnect behavior just
to keep an old caller compiling. Trusted direct third-party sled access is outside
this facade, not a supported compatibility workaround.

## Example: propagate admission and IO errors

```rust
use l400::storage::{open_sled_db, SledDb, SledTree};
use std::path::Path;

fn put_and_read(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let db: SledDb = open_sled_db(path)?;
    let records: SledTree = db.open_tree("PF_MEMBER")?;
    records.insert(b"key", &b"value"[..])?;
    db.flush()?;
    let value = records.get(b"key")?;
    let count = records.len()?;
    let empty = records.is_empty()?;
    let names = db.tree_names()?;
    let _snapshot = (value, count, empty, names);
    Ok(())
}
```

These are observations from admitted operations, not a transaction, continuous
integrity proof or evidence that a caller received success. If a final validation
fails after an effect, preserve the error and effect as partial/uncertain. Do not
retry the mutation or fabricate rollback. Public flush can reject a closed owner;
owned Drop is not a new operation grant or full backend/namespace closure receipt.

## Example: an iterator error must not become an empty result

```rust
use l400::storage::{SledIter, SledTree};

fn keys(records: &SledTree) -> Result<Vec<Vec<u8>>, Box<dyn std::error::Error>> {
    let rows: SledIter = records.scan_prefix(b"key");
    let mut keys = Vec::new();
    for row in rows {
        let (key, _value) = row?;
        keys.push(key.to_vec());
    }
    Ok(keys)
}
```

Do not use filter_map(Result::ok), unwrap_or_default or count alone to certify
successful rows: count also counts an Err item. A non-exhausted iterator that observes revocation produces an
explicit Err once, then fuses in both directions. An already exhausted/fused
iterator stays fused; it does not perform another backend access or emit a new Err. Even an exhausted iterator
retains its Backend owner until the iterator value is destroyed. A surviving clone
retains ownership, not fresh authority; each use still checks closed/foreign scope,
cancellation and captured identity. Passing a clone across a thread does not
reconstruct authority from that thread's UID or context.

## Inspected repository consumers

| Actual consumer | Migration and preserved contract |
| --- | --- |
| db.rs PhysicalFileStorage / LogicalFileStorage | Internal Db/Tree aliases now name the guarded facade; public PF/LF method signatures and independent *USE/Change/descriptor guards remain. |
| db/metadata.rs Operation.db | Its inherited Db alias is guarded; the actual backend borrow remains until the operation dies. Existing metadata writer serialization/partial-error behavior remains. |
| dtaq.rs DataQueueStorage plus fifo/keyed/capacity/byte_capacity | Internal Db/Tree aliases and length assertions migrated; queue health, CAS/flush uncertainty and no-replay semantics remain. Iteration propagates each error. |
| service storage/PF/LF/metadata fixture tests | Guarded observations reject after revocation. The original data oracles inspect only new owned fixtures offline after destroying all original resources and observing root-lock release. Reopened inventory comparisons use exact sets. |
| storage private cache flush | Encapsulated raw backend is kept for exactly owned teardown; it does not expose a client escape or prove global closure. |

PostgreSQL Database/Job and dtaq::backup::logical raw Config inspection are separate
consumers/gates. No new acceptance of their closure, native runtime, SQL, abort
containment or global quiescence follows from this migration. RetainOnly remains;
Ended, retirement, controlled cleanup, normal wire, repair and replay stay closed.
