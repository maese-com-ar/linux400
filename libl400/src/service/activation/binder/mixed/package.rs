//! Bounded closed-graph transport of exact mixed artifacts. No filesystem
//! extraction, native module loader, credentials or serialized function pointers.
use super::*;
use std::{collections::BTreeMap, sync::RwLock};
const MAGIC: &[u8] = b"L400MIXGRAPH1";
const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_INDEX: usize = 32768;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    reference: String,
    object_id: String,
    language: Language,
    artifact_sha256: String,
    length: usize,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Index {
    version: u32,
    root: String,
    nodes: Vec<Metadata>,
}
pub struct Member<'a> {
    pub reference: &'a str,
    pub object_id: &'a str,
    pub registry: &'a Registry<State>,
}
pub struct Node {
    metadata: Metadata,
    artifact: Vec<u8>,
    carrier: Carrier,
}
impl Node {
    pub fn reference(&self) -> &str {
        &self.metadata.reference
    }
    pub fn object_id(&self) -> &str {
        &self.metadata.object_id
    }
    pub fn language(&self) -> Language {
        self.metadata.language
    }
    pub fn artifact(&self) -> &[u8] {
        &self.artifact
    }
    pub fn descriptor(&self) -> &Descriptor {
        &self.carrier.descriptor
    }
    pub fn profile(&self) -> &Profile {
        &self.carrier.profile
    }
}
pub struct Package {
    root: String,
    nodes: Vec<Node>,
}
impl Package {
    pub fn new(root: &str, members: &[Member<'_>]) -> Result<Self, Error> {
        let mut nodes = Vec::new();
        for m in members {
            let artifact = m.registry.artifact()?;
            let carrier = Carrier::decode(&artifact)?;
            nodes.push(Node {
                metadata: Metadata {
                    reference: m.reference.into(),
                    object_id: m.object_id.into(),
                    language: carrier.language,
                    artifact_sha256: crate::spool::digest(&artifact),
                    length: artifact.len(),
                },
                artifact,
                carrier,
            });
        }
        nodes.sort_by(|a, b| a.metadata.reference.cmp(&b.metadata.reference));
        let p = Self {
            root: root.into(),
            nodes,
        };
        p.validate()?;
        p.bytes()?;
        Ok(p)
    }
    pub fn root(&self) -> &str {
        &self.root
    }
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }
    fn validate(&self) -> Result<(), Error> {
        if self.nodes.is_empty() || self.nodes.len() > 8 {
            return Err(invalid("Graph package node bound"));
        }
        if self
            .nodes
            .windows(2)
            .any(|w| w[0].metadata.reference >= w[1].metadata.reference)
        {
            return Err(invalid("Sorted unique package references required"));
        }
        let mut refs = BTreeMap::new();
        let mut ids = BTreeSet::new();
        for (at, node) in self.nodes.iter().enumerate() {
            let m = &node.metadata;
            let (lib, name) = m
                .reference
                .split_once('/')
                .ok_or(invalid("Package qualified reference"))?;
            l400_format_file::FileName::new(lib, name)
                .map_err(|_| invalid("Package canonical reference"))?;
            if lib == "QTEMP"
                || m.object_id.is_empty()
                || m.object_id.len() > 128
                || !m.object_id.bytes().all(|b| b.is_ascii_graphic())
                || !ids.insert(&m.object_id)
                || refs.insert(m.reference.clone(), at).is_some()
                || m.language != node.carrier.language
                || m.length != node.artifact.len()
                || m.artifact_sha256 != crate::spool::digest(&node.artifact)
            {
                return Err(invalid("Package identity/language/integrity"));
            }
        }
        let root = *refs
            .get(&self.root)
            .ok_or(invalid("Package root missing"))?;
        fn visit(
            at: usize,
            nodes: &[Node],
            refs: &BTreeMap<String, usize>,
            active: &mut BTreeSet<usize>,
            done: &mut BTreeSet<usize>,
        ) -> Result<(), Error> {
            if active.contains(&at) {
                return Err(invalid("Cyclic package graph"));
            }
            if done.contains(&at) {
                return Ok(());
            }
            active.insert(at);
            for i in &nodes[at].carrier.profile.imports {
                let target = *refs
                    .get(&i.service)
                    .ok_or(invalid("Package dependency missing"))?;
                let n = &nodes[target];
                if i.object_id != n.metadata.object_id
                    || i.artifact_sha256 != n.metadata.artifact_sha256
                    || !n.carrier.descriptor.exports.contains(&i.export)
                {
                    return Err(invalid("Package full dependency pin mismatch"));
                }
                visit(target, nodes, refs, active, done)?;
            }
            active.remove(&at);
            done.insert(at);
            Ok(())
        }
        let mut done = BTreeSet::new();
        visit(root, &self.nodes, &refs, &mut BTreeSet::new(), &mut done)?;
        if done.len() != self.nodes.len() {
            return Err(invalid("Unreachable package members"));
        }
        Ok(())
    }
    pub fn bytes(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let index = Index {
            version: 1,
            root: self.root.clone(),
            nodes: self.nodes.iter().map(|n| n.metadata.clone()).collect(),
        };
        let header = serde_json::to_vec(&index).map_err(|_| invalid("Package index encoding"))?;
        if header.len() > MAX_INDEX {
            return Err(Error::Capacity);
        }
        let total = self
            .nodes
            .iter()
            .try_fold(MAGIC.len() + 4 + header.len(), |n, e| {
                n.checked_add(e.artifact.len()).ok_or(Error::Capacity)
            })?;
        if total > MAX_BYTES {
            return Err(Error::Capacity);
        }
        let mut out = Vec::with_capacity(total);
        out.extend(MAGIC);
        out.extend((header.len() as u32).to_le_bytes());
        out.extend(header);
        for n in &self.nodes {
            out.extend(&n.artifact);
        }
        Ok(out)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let start = MAGIC.len() + 4;
        if bytes.len() > MAX_BYTES || bytes.len() < start || !bytes.starts_with(MAGIC) {
            return Err(invalid("Bounded graph package framing"));
        }
        let n = u32::from_le_bytes(bytes[MAGIC.len()..start].try_into().unwrap()) as usize;
        if n == 0 || n > MAX_INDEX || n >= bytes.len() - start {
            return Err(invalid("Graph package index bounds"));
        }
        let index: Index = serde_json::from_slice(&bytes[start..start + n])
            .map_err(|_| invalid("Graph package index schema"))?;
        if index.version != 1
            || index.nodes.is_empty()
            || index.nodes.len() > 8
            || serde_json::to_vec(&index).map_err(|_| invalid("Package index encoding"))?
                != bytes[start..start + n]
        {
            return Err(invalid("Canonical graph package index required"));
        }
        let mut offset = start + n;
        let mut nodes = Vec::new();
        for m in index.nodes {
            let end = offset.checked_add(m.length).ok_or(Error::Capacity)?;
            if m.length == 0 || end > bytes.len() {
                return Err(invalid("Package artifact bounds"));
            }
            let artifact = bytes[offset..end].to_vec();
            let carrier = Carrier::decode(&artifact)?;
            nodes.push(Node {
                metadata: m,
                artifact,
                carrier,
            });
            offset = end;
        }
        if offset != bytes.len() {
            return Err(invalid("Trailing package bytes"));
        }
        let p = Self {
            root: index.root,
            nodes,
        };
        p.validate()?;
        if p.bytes()? != bytes {
            return Err(invalid("Canonical graph package required"));
        }
        Ok(p)
    }
    /// Only match already linked, reviewed registrations; data never creates a
    /// factory or authorizes loading bytes. Other unrelated host entries are fine.
    pub fn verify_registrations(&self, registries: &[Registry<State>]) -> Result<(), Error> {
        for n in &self.nodes {
            let mut found = false;
            for r in registries {
                if r.artifact()? == n.artifact {
                    found = true;
                    break;
                }
            }
            if !found {
                return Err(invalid("Package lacks exact trusted linked registration"));
            }
        }
        Ok(())
    }
    pub fn link<'g>(
        &self,
        binder: &'g Binder<State>,
        owner: &'g Owner,
        job: &'g Job<State>,
        catalog: &'g RwLock<()>,
    ) -> Result<imports::Graph<'g, State>, Error> {
        for n in &self.nodes {
            if !binder.registries.iter().any(|r| {
                r.descriptor == n.carrier.descriptor
                    && r.artifact().is_ok_and(|bytes| bytes == n.artifact)
            }) {
                return Err(invalid("Package lacks exact trusted linked registration"));
            }
        }
        let root = self
            .nodes
            .iter()
            .find(|n| n.metadata.reference == self.root)
            .ok_or(invalid("Package root missing"))?;
        let pin = imports::Import {
            alias: "ROOT".into(),
            service: self.root.clone(),
            object_id: root.metadata.object_id.clone(),
            artifact_sha256: root.metadata.artifact_sha256.clone(),
            export: root
                .carrier
                .descriptor
                .exports
                .first()
                .ok_or(invalid("Package root export missing"))?
                .clone(),
        };
        imports::Graph::link_pinned(binder, owner, job, catalog, &pin, &root.carrier.descriptor)
    }
}
