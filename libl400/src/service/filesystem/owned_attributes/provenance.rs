//! Ephemeral issuance evidence. Only the actual publishing Guard can insert.
//! Nothing is loaded from records, paths or serialized authority. Eviction and
//! process restart lose evidence; neither authorizes recovery or replay.
use super::*;
use std::collections::VecDeque;

// Bounds both open descriptors and retained payloads (each already <=1MB).
// Old entries are forgotten, never reconstructed. This is not an audit store.
const CAPACITY: usize = 64;
#[derive(Default)]
pub(in crate::service) struct PublicationRegistry {
    issued: VecDeque<Publication>,
}
struct Publication {
    id: String,
    audit: bool,
    file: File,
    stamp: inspect::Stamp,
    bytes: Vec<u8>,
    target: File,
    library: File,
    object_type: Vec<u8>,
    expected_id: String,
    context: crate::context::ExecutionContext,
}

pub(super) fn issue(guard: &Guard, audit: bool, id: &str, file: &File, payload: &[u8]) {
    // Advisory evidence cannot make a successful publisher fail or confer
    // permission. Busy/poisoned registry or descriptor failure forgets evidence.
    let _ = (|| -> io::Result<()> {
        if guard.access != Access::Mutation {
            return Err(denied("Read-only origin cannot issue publication evidence"));
        }
        guard.check()?;
        if payload.len() > 1_000_000 {
            return Err(invalid("Publication witness exceeds input bound"));
        }
        // Keep the actual file alive, preventing inode reuse while evidence exists.
        // No Lease/Arc back-reference: the original owner contains this registry.
        let file = file.try_clone()?;
        let publication = Publication {
            id: id.into(),
            audit,
            stamp: inspect::stamp(&file)?,
            file,
            bytes: payload.into(),
            target: guard.object.try_clone()?,
            library: guard.library.try_clone()?,
            object_type: guard.object_type.clone(),
            expected_id: guard.expected_id.clone(),
            context: guard.context.clone(),
        };
        let mut registry = guard
            .lifetime
            .original_catalog_publications()?
            .try_lock()
            .map_err(|_| denied("Original publication evidence unavailable"))?;
        guard.check()?;
        if registry.issued.len() == CAPACITY {
            registry.issued.pop_front();
        }
        registry.issued.push_back(publication);
        Ok(())
    })();
}

pub(super) fn observe_publication(
    guard: &Guard,
    audit: bool,
    temporary: bool,
    id: &str,
    file: &File,
    bytes: &[u8],
) -> io::Result<inspect::Provenance> {
    use inspect::Provenance;
    guard.check()?;
    if temporary {
        // Publication witness is issued only after canonical publication,
        // directory sync and validation returned successfully to the producer.
        return Ok(Provenance::NotAttested);
    }
    let Ok(registry) = guard.lifetime.original_catalog_publications()?.try_lock() else {
        guard.check()?;
        return Ok(Provenance::NotAttested);
    };
    let now = inspect::stamp(file)?;
    let target = guard.object.metadata()?;
    let library = guard.library.metadata()?;
    let found = registry.issued.iter().any(|issued| {
        issued.id == id
            && issued.audit == audit
            && issued.bytes == bytes
            && issued.stamp == now
            && inspect::stamp(&issued.file).is_ok_and(|s| s == issued.stamp)
            && issued
                .target
                .metadata()
                .is_ok_and(|m| (m.dev(), m.ino()) == (target.dev(), target.ino()))
            && issued
                .library
                .metadata()
                .is_ok_and(|m| (m.dev(), m.ino()) == (library.dev(), library.ino()))
            && issued.object_type == guard.object_type
            && issued.expected_id == guard.expected_id
            && issued.context.identity == guard.context.identity
            && issued.context.root == guard.context.root
            && issued.context.qtemp == guard.context.qtemp
            && issued.context.current_library == guard.context.current_library
            && issued.context.library_list == guard.context.library_list
    });
    guard.check()?;
    Ok(if found {
        Provenance::LiveOriginalPublicationObserved
    } else {
        Provenance::NotAttested
    })
}
