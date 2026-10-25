//! Typed borrowed imports for reviewed, own statically linked producers.
//! No loader, installed dispatcher, implicit globals or transaction/replay hooks.
use super::*;
use std::{cell::Cell, collections::BTreeSet, sync::RwLock};
pub(super) const ABI: &str = "l400-service-borrowed-imports-v1";
pub const CONTEXT: &str = "borrowed-imports-v1";
pub mod resources;
const MAX_PLAN: usize = 32768;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Import {
    pub alias: String,
    pub service: String,
    pub object_id: String,
    pub artifact_sha256: String,
    pub export: Export,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub profile_version: u32,
    pub context: String,
    pub imports: Vec<Import>,
}
impl Profile {
    fn validate(&self) -> Result<(), Error> {
        if !matches!(
            (self.profile_version, self.context.as_str()),
            (1, CONTEXT) | (2, resources::CONTEXT)
        ) || self.imports.len() > 32
        {
            return Err(invalid("Borrowed import profile/version/bounds"));
        }
        let mut aliases = BTreeSet::new();
        for i in &self.imports {
            let (library, object) = i
                .service
                .split_once('/')
                .ok_or(invalid("Explicit import reference"))?;
            l400_format_file::FileName::new(library, object)
                .map_err(|_| invalid("Canonical import reference"))?;
            if library == "QTEMP"
                || !name(&i.alias)
                || !aliases.insert(&i.alias)
                || i.object_id.is_empty()
                || i.object_id.len() > 128
                || !i.object_id.bytes().all(|b| b.is_ascii_graphic())
                || !crate::compiler::rpg_descriptor::sha256_text(&i.artifact_sha256)
            {
                return Err(invalid("Import alias/identity/digest"));
            }
            i.export.validate()?;
            if i.export.context != self.context {
                return Err(invalid("All graph entries require shared borrowed context"));
            }
        }
        Ok(())
    }
    pub fn bytes(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let b = serde_json::to_vec(self).map_err(|_| invalid("Profile encoding"))?;
        if b.len() > MAX_PLAN {
            return Err(Error::Capacity);
        }
        Ok(b)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.is_empty() || bytes.len() > MAX_PLAN {
            return Err(Error::Capacity);
        }
        let p: Self = serde_json::from_slice(bytes).map_err(|_| invalid("Profile schema"))?;
        p.bytes()?;
        Ok(p)
    }
}
/// Explicit new descriptor; legacy context:none and its constructors are unchanged.
pub fn descriptor(provider: String, producer: String, exports: Vec<Export>) -> Descriptor {
    Descriptor {
        descriptor_version: 2,
        abi: ABI.into(),
        provider,
        producer,
        target: Target::current(),
        exports,
    }
}
pub type Entry<S> =
    fn(&mut S, &mut Arguments<'_>, &mut Context<'_, '_, S>) -> Result<Option<String>, String>;
pub struct LinkedExport<S> {
    pub contract: Export,
    pub entry: Entry<S>,
}

/// Trusted host associates already reviewed linked code and its exact source/build
/// payload. The embedded profile fixes dependencies but never proves provenance.
pub fn registry<S>(
    descriptor: Descriptor,
    profile: Profile,
    payload: Vec<u8>,
    exports: Vec<LinkedExport<S>>,
    factory: impl Fn() -> Result<S, String> + Send + Sync + 'static,
) -> Result<Registry<S>, Error> {
    descriptor.validate()?;
    if descriptor.descriptor_version != 2
        || profile.profile_version != 1
        || profile.context != CONTEXT
        || exports.len() != descriptor.exports.len()
        || !exports
            .iter()
            .zip(&descriptor.exports)
            .all(|(a, b)| a.contract == *b)
        || payload.is_empty()
    {
        return Err(invalid("Typed borrowed registration/entry table"));
    }
    let bound = bound_payload(&profile, &payload)?;
    Artifact::encode(&descriptor, &bound)?;
    Ok(Registry {
        descriptor,
        payload: bound,
        exports: exports
            .into_iter()
            .map(|e| ResolvedExport {
                contract: e.contract,
                entry: EntryPoint::Borrowed(e.entry),
            })
            .collect(),
        profile: Some(profile),
        resource_requirements: None,
        factory: Box::new(factory),
    })
}

pub(super) fn bound_payload(profile: &Profile, payload: &[u8]) -> Result<Vec<u8>, Error> {
    let plan = profile.bytes()?;
    let mut bound = b"L400IMPORTRECIPE1".to_vec();
    bound.extend_from_slice(&(plan.len() as u32).to_le_bytes());
    bound.extend_from_slice(&plan);
    bound.extend_from_slice(payload);
    Ok(bound)
}
pub(super) fn split_payload(payload: &[u8]) -> Result<(Profile, &[u8]), Error> {
    let magic = b"L400IMPORTRECIPE1";
    if !payload.starts_with(magic) || payload.len() < magic.len() + 4 {
        return Err(invalid("Borrowed recipe framing"));
    }
    let offset = magic.len() + 4;
    let n = u32::from_le_bytes(payload[magic.len()..offset].try_into().unwrap()) as usize;
    if n == 0 || n > MAX_PLAN || n >= payload.len() - offset {
        return Err(invalid("Borrowed recipe bounds"));
    }
    let p = Profile::decode(&payload[offset..offset + n])?;
    if p.bytes()? != payload[offset..offset + n] {
        return Err(invalid("Canonical borrowed recipe required"));
    }
    Ok((p, &payload[offset + n..]))
}
/// Cooperative work/call budget, never CPU enforcement or interruption of native
/// code. Participating own producers charge their work through Context::work.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub work: u64,
    pub calls: u32,
    pub depth: usize,
}
struct Budget {
    work: u64,
    calls: u32,
    depth: usize,
    stack: Vec<usize>,
    local_depth: usize,
    rejected: bool,
}
impl Budget {
    fn new(l: Limits) -> Result<Self, Error> {
        if !(1..=1_000_000).contains(&l.work)
            || !(1..=4096).contains(&l.calls)
            || !(1..=8).contains(&l.depth)
        {
            return Err(invalid("Shared work1..1000000/calls1..4096/depth1..8"));
        }
        Ok(Self {
            work: l.work,
            calls: l.calls,
            depth: l.depth,
            stack: vec![],
            local_depth: 0,
            rejected: false,
        })
    }
    fn check(&self) -> Result<(), Error> {
        if self.rejected {
            Err(invalid("Shared invocation rejected; no acceptance"))
        } else {
            Ok(())
        }
    }
    fn work(&mut self, units: u64) -> Result<(), Error> {
        self.check()?;
        if units == 0 || units > self.work {
            self.rejected = true;
            return Err(invalid("Shared work budget exhausted/invalid charge"));
        }
        self.work -= units;
        Ok(())
    }
    fn enter(&mut self, node: usize) -> Result<(), Error> {
        self.check()?;
        if self.calls == 0
            || self.stack.len() + self.local_depth >= self.depth
            || self.stack.contains(&node)
        {
            self.rejected = true;
            return Err(invalid("Shared calls/depth/reentry rejected"));
        }
        self.work(1)?;
        self.calls -= 1;
        self.stack.push(node);
        Ok(())
    }
}
struct Pending<S> {
    version: Version,
    registry: Arc<Registry<S>>,
    edges: Vec<(Import, usize)>,
}
struct Node<S> {
    service: Service<S>,
    edges: Vec<(Import, usize)>,
}

/// One pinned acyclic graph, borrowing existing owner/job/catalog and residence.
/// All selections are preflighted before any factory; subsequent construction
/// errors can retain earlier E2 instances/effects, never implicitly roll them back.
pub struct Graph<'g, S> {
    binder: &'g Binder<S>,
    owner: &'g Owner,
    job: &'g Job<S>,
    catalog: &'g RwLock<()>,
    nodes: Vec<Node<S>>,
    invalid: Cell<bool>,
}
impl<'g, S> Graph<'g, S> {
    fn visit(
        binder: &Binder<S>,
        owner: &Owner,
        reference: &str,
        expected: Option<&Import>,
        nodes: &mut Vec<Pending<S>>,
        stack: &mut BTreeSet<String>,
    ) -> Result<usize, Error> {
        if let Some(guard) = &binder.admission_guard {
            guard()?;
        }
        if stack.contains(reference) {
            return Err(invalid("Cyclic service imports/reentry"));
        }
        let image = owner.image(reference)?;
        if expected.is_some_and(|i| {
            i.object_id != image.version.object_id || i.artifact_sha256 != image.version.digest
        }) {
            return Err(Error::VersionChanged);
        }
        if let Some(n) = nodes.iter().position(|n| n.version.reference == reference) {
            if nodes[n].version != image.version {
                return Err(Error::VersionChanged);
            }
            return Ok(n);
        }
        if nodes.len() >= 8
            || nodes
                .iter()
                .any(|n| n.version.object_id == image.version.object_id)
        {
            return Err(Error::Capacity);
        }
        let artifact = Artifact::decode(image.bytes())?;
        let registry = binder
            .registries
            .iter()
            .find(|r| r.descriptor == artifact.descriptor && r.payload == artifact.payload)
            .ok_or(invalid("Dependency lacks trusted linked registration"))?
            .clone();
        let profile = registry
            .profile
            .as_ref()
            .ok_or(invalid("Graph dependency lacks borrowed profile"))?;
        profile.bytes()?;
        let imports = profile.imports.clone();
        let index = nodes.len();
        nodes.push(Pending {
            version: image.version,
            registry,
            edges: vec![],
        });
        stack.insert(reference.into());
        let mut edges = vec![];
        for i in imports {
            let target = Self::visit(binder, owner, &i.service, Some(&i), nodes, stack)?;
            if !nodes[target]
                .registry
                .descriptor
                .exports
                .contains(&i.export)
            {
                return Err(invalid("Pinned dependency full export mismatch"));
            }
            edges.push((i, target));
        }
        nodes[index].edges = edges;
        stack.remove(reference);
        Ok(index)
    }
    /// Complete pinned plan validation without constructing resident state.
    pub(in crate::service::activation::binder) fn preflight(
        binder: &Binder<S>,
        owner: &Owner,
        catalog: &RwLock<()>,
        root: &Import,
        expected: &Descriptor,
    ) -> Result<(), Error> {
        let _read = catalog.try_read().map_err(|_| Error::Busy)?;
        let mut pending = vec![];
        Self::visit(
            binder,
            owner,
            &root.service,
            Some(root),
            &mut pending,
            &mut BTreeSet::new(),
        )?;
        if pending[0].registry.descriptor != *expected {
            return Err(invalid("Root full descriptor mismatch"));
        }
        Ok(())
    }
    pub fn link(
        binder: &'g Binder<S>,
        owner: &'g Owner,
        job: &'g Job<S>,
        catalog: &'g RwLock<()>,
        root: &str,
        expected: &Descriptor,
    ) -> Result<Self, Error> {
        Self::link_inner(binder, owner, job, catalog, root, expected, None)
    }
    pub(super) fn link_pinned(
        binder: &'g Binder<S>,
        owner: &'g Owner,
        job: &'g Job<S>,
        catalog: &'g RwLock<()>,
        root: &Import,
        expected: &Descriptor,
    ) -> Result<Self, Error> {
        Self::link_inner(
            binder,
            owner,
            job,
            catalog,
            &root.service,
            expected,
            Some(root),
        )
    }
    fn link_inner(
        binder: &'g Binder<S>,
        owner: &'g Owner,
        job: &'g Job<S>,
        catalog: &'g RwLock<()>,
        root: &str,
        expected: &Descriptor,
        pin: Option<&Import>,
    ) -> Result<Self, Error> {
        let _read = catalog.try_read().map_err(|_| Error::Busy)?;
        binder.manager.job(owner, &job.handle, false)?;
        let mut pending = vec![];
        Self::visit(binder, owner, root, pin, &mut pending, &mut BTreeSet::new())?;
        if pending[0].registry.descriptor != *expected {
            return Err(invalid("Root full descriptor mismatch"));
        }
        let mut nodes = vec![];
        for p in &pending {
            for q in &pending {
                owner.verify(&q.version)?;
            }
            let linked =
                binder.bind_registered(owner, job, &p.version.reference, &p.registry.descriptor);
            // A constructor error can carry private data from another declared
            // dependency too. Reauthorize the full graph before disclosing either
            // outcome; retain previous construction effects/instances on failure.
            for q in &pending {
                owner.verify(&q.version)?;
            }
            let service = linked?;
            if service.binding.version() != &p.version {
                return Err(Error::VersionChanged);
            }
            nodes.push(Node {
                service,
                edges: p.edges.clone(),
            });
        }
        let graph = Self {
            binder,
            owner,
            job,
            catalog,
            nodes,
            invalid: Cell::new(false),
        };
        graph.check()?;
        Ok(graph)
    }
    fn check(&self) -> Result<(), Error> {
        if let Some(guard) = &self.binder.admission_guard {
            guard()?;
        }
        if self.invalid.get() {
            return Err(Error::VersionChanged);
        }
        let result = self.nodes.iter().try_for_each(|n| {
            self.binder
                .manager
                .check_binding(self.owner, &self.job.handle, &n.service.binding)
        });
        if matches!(
            result,
            Err(Error::VersionChanged | Error::OwnerChanged | Error::Closed | Error::Closing)
        ) {
            self.invalid.set(true);
        }
        result
    }
    fn run(
        &self,
        node: usize,
        export: &Export,
        inputs: &[&str],
        capacity: usize,
        execution: (&mut Budget, Option<&dyn resources::Access>),
        accept: impl FnOnce(&[u8], Reply),
    ) -> Result<(), Error> {
        let (budget, resources) = execution;
        budget.enter(node)?;
        let result = (|| {
            if let Err(e) = self.check() {
                budget.rejected = true;
                return Err(e);
            }
            let procedure = self.nodes[node].service.resolve(export)?;
            let mut args = Arguments::new(export, inputs)?;
            let mut wire = vec![0; MAX_COPY_OUT];
            let called = self.binder.manager.invoke(
                self.owner,
                &self.job.handle,
                &procedure.binding,
                &mut wire,
                |resident| {
                    if !Arc::ptr_eq(&resident.registry, &procedure.registry) {
                        return Err("Resident graph association mismatch".into());
                    }

                    let mut context = Context {
                        graph: self,
                        budget,
                        node,
                        local_frames: 0,
                        resources,
                    };
                    let outcome = match procedure.registry.exports[procedure.export].entry {
                        EntryPoint::Borrowed(entry) => {
                            entry(&mut resident.state, &mut args, &mut context)
                        }
                        EntryPoint::Resources(entry) => {
                            let mut resource_context = resources::Context { inner: context };
                            let result =
                                entry(&mut resident.state, &mut args, &mut resource_context);
                            context = resource_context.inner;
                            result
                        }
                        EntryPoint::Plain(_) => return Err("Borrowed entry required".into()),
                    };
                    // A producer cannot leak depth or refund an ancestor's frames.
                    if context.local_frames != 0 {
                        context.budget.rejected = true;
                        context.budget.local_depth -= context.local_frames;
                    }
                    self.check().map_err(|e| e.to_string())?;
                    budget.check().map_err(|e| e.to_string())?;
                    let reply = args.reply(outcome?).map_err(|e| e.to_string())?;
                    serde_json::to_vec(&reply).map_err(|_| "Graph reply encoding".into())
                },
            );
            if let Err(e) = self.check() {
                budget.rejected = true;
                return Err(e);
            }
            budget.check()?;
            let length = called?;
            if length > capacity {
                return Err(Error::Capacity);
            }
            let reply = procedure.decode_reply(&wire[..length])?;
            self.binder
                .manager
                .accept(self.owner, &self.job.handle, &procedure.binding, || {
                    self.check()?;
                    budget.check()?;
                    accept(&wire[..length], reply);
                    Ok(())
                })?
        })();
        budget.stack.pop();
        result
    }
    pub fn invoke(
        &self,
        export: &Export,
        inputs: &[&str],
        limits: Limits,
        output: &mut [u8],
    ) -> Result<usize, Error> {
        if output.len() > MAX_COPY_OUT {
            return Err(Error::Capacity);
        }
        if self.nodes[0].service.registry.descriptor.descriptor_version != 2 {
            return Err(invalid(
                "Resource profile requires explicit resource invocation",
            ));
        }
        let _read = self.catalog.try_read().map_err(|_| Error::Busy)?;
        let mut budget = Budget::new(limits)?;
        let mut length = 0;
        self.run(
            0,
            export,
            inputs,
            output.len(),
            (&mut budget, None),
            |bytes, _| {
                output[..bytes.len()].copy_from_slice(bytes);
                length = bytes.len();
            },
        )?;
        Ok(length)
    }
}
/// Borrow lasts exactly one native entry. No owner, raw pointers, mutable graph,
/// new credentials, SQL context, budget reset or ability to retain a dispatcher.
pub struct Context<'a, 'g, S> {
    graph: &'a Graph<'g, S>,
    budget: &'a mut Budget,
    node: usize,
    local_frames: usize,
    resources: Option<&'a dyn resources::Access>,
}
impl<S> Context<'_, '_, S> {
    /// Local producer call frames share the same maximum as service graph frames.
    /// Leave may release only frames entered by this entry, never its ancestors.
    pub fn enter_local(&mut self) -> Result<(), String> {
        self.budget.check().map_err(|e| e.to_string())?;
        if self.budget.stack.len() + self.budget.local_depth >= self.budget.depth {
            self.budget.rejected = true;
            return Err("Shared local/service depth exhausted".into());
        }
        self.budget.local_depth += 1;
        self.local_frames += 1;
        Ok(())
    }
    pub fn leave_local(&mut self) {
        if self.local_frames == 0 {
            self.budget.rejected = true;
        } else {
            self.local_frames -= 1;
            self.budget.local_depth -= 1;
        }
    }

    pub fn work(&mut self, units: u64) -> Result<(), String> {
        self.budget.work(units).map_err(|e| e.to_string())
    }
    /// Infallible acceptance runs only after full response/authority validation.
    /// Producer-side effects already made are retained on any later failure.
    pub fn invoke(
        &mut self,
        alias: &str,
        inputs: &[&str],
        accept: impl FnOnce(Reply),
    ) -> Result<(), String> {
        self.invoke_checked(alias, inputs, accept)
            .map_err(|e| e.to_string())
    }
    pub(super) fn reject(&mut self) {
        self.budget.rejected = true;
    }
    pub(super) fn is_rejected(&self) -> bool {
        self.budget.rejected
    }
    pub(super) fn invoke_checked(
        &mut self,
        alias: &str,
        inputs: &[&str],
        accept: impl FnOnce(Reply),
    ) -> Result<(), Error> {
        let Some((i, target)) = self.graph.nodes[self.node]
            .edges
            .iter()
            .find(|(i, _)| i.alias == alias)
        else {
            self.budget.rejected = true;
            return Err(invalid("Undeclared producer import"));
        };
        self.graph.run(
            *target,
            &i.export,
            inputs,
            MAX_COPY_OUT,
            (self.budget, self.resources),
            |_, reply| accept(reply),
        )
    }
}

#[cfg(test)]
mod tests;
