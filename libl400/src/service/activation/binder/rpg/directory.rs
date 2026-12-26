//! Explicit native RPG client imports selected from a pinned local BNDDIR.
//! Only existing trusted registrations are bound; no loader/installed dispatch.
use super::*;
use crate::service::{binding_directory, service_program as catalog};
use l400_rpg_frontend::native::service::{Dispatcher, Transfer};
use std::{cell::Cell, collections::BTreeMap, sync::RwLock};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub service: String,
    pub export: Export,
}
/// Exact caller-supplied import selection. No first-match search or renaming.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub link_version: u32,
    pub directory: String,
    pub directory_sha256: String,
    pub imports: Vec<Selection>,
}
impl Link {
    fn validate(&self) -> Result<(), Error> {
        if self.link_version != 1
            || self.imports.is_empty()
            || self.imports.len() > 32
            || !crate::compiler::rpg_descriptor::sha256_text(&self.directory_sha256)
        {
            return Err(invalid("Directory import plan version/bounds/digest"));
        }
        for reference in
            std::iter::once(&self.directory).chain(self.imports.iter().map(|i| &i.service))
        {
            let reference = reference.to_ascii_uppercase();
            let (lib, name) = reference
                .split_once('/')
                .ok_or(invalid("Explicit directory import reference required"))?;
            l400_format_file::FileName::new(lib, name)
                .map_err(|_| invalid("Invalid directory import reference"))?;
            if lib == "QTEMP" {
                return Err(invalid("Permanent directory import reference required"));
            }
        }
        let mut names = std::collections::BTreeSet::new();
        for i in &self.imports {
            i.export.validate()?;
            if !names.insert(&i.export.name) {
                return Err(invalid("Duplicate directory import name"));
            }
        }
        Ok(())
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.is_empty() || bytes.len() > 128 * 1024 {
            return Err(invalid("Directory import plan byte bounds"));
        }
        let link: Self =
            serde_json::from_slice(bytes).map_err(|_| invalid("Directory import plan schema"))?;
        link.validate()?;
        Ok(link)
    }
    pub fn bytes(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let bytes =
            serde_json::to_vec(self).map_err(|_| invalid("Directory import plan encoding"))?;
        if bytes.len() > 128 * 1024 {
            return Err(invalid("Directory import plan byte bounds"));
        }
        Ok(bytes)
    }
}
struct Source {
    entry: binding_directory::Entry,
    attribute: String,
    descriptor: Descriptor,
}
struct CatalogPin<'a> {
    owner: &'a Owner,
    directory: binding_directory::Pin,
    sources: Vec<Source>,
    invalid: Cell<bool>,
}
impl CatalogPin<'_> {
    fn check(&self) -> Result<(), Error> {
        if self.invalid.get() {
            return Err(Error::VersionChanged);
        }
        let result = self.check_current();
        if matches!(result, Err(Error::VersionChanged | Error::OwnerChanged)) {
            self.invalid.set(true);
        }
        result
    }
    fn check_current(&self) -> Result<(), Error> {
        self.owner.fresh()?;
        let reader = catalog::Reader {
            root: &self.owner.root,
            identity: &self.owner.identity,
        };
        if crate::cancellation::requested() || crate::service::filesystem::pending(reader.root)? {
            return Err(Error::Busy);
        }
        self.directory.verify(&reader)?;
        for source in &self.sources {
            // The existing owner capture checks current NSS/namespace/USE/EXECUTE.
            // Compare version before parsing again, so corrupt bytes invalidate
            // this link too rather than reviving it after an observed rollback.
            let image = self.owner.image(&source.entry.reference)?;
            if image.version().object_id() != source.entry.object_id
                || image.version().digest() != source.entry.artifact_sha256
            {
                return Err(Error::VersionChanged);
            }
            let path = reader.path(&source.entry.reference)?;
            let bytes = reader.capture(&path, "*SRVPGM", &source.attribute)?;
            if bytes != image.bytes() {
                return Err(Error::VersionChanged);
            }
        }
        Ok(())
    }
}

/// Borrowed program consumer, not an installed job entry or native dependency loader.
pub struct DirectoryImports<'a, S> {
    inner: Imports<'a, S>,
    pin: CatalogPin<'a>,
    catalog: &'a RwLock<()>,
}
impl<'a, S> DirectoryImports<'a, S> {
    /// Validate every selection/registration before starting any provider factory.
    /// A later race, capacity or constructor error may leave earlier E2 instances
    /// resident. The trusted host must close/reclaim them explicitly, never replay
    /// or promise transaction rollback of native construction.
    pub fn link(
        binder: &'a Binder<S>,
        owner: &'a Owner,
        job: &'a Job<S>,
        catalog_lock: &'a RwLock<()>,
        link: &Link,
        signatures: &[Signature],
    ) -> Result<Self, Error> {
        let _read = catalog_lock.try_read().map_err(|_| Error::Busy)?;
        owner.fresh()?;
        let reader = catalog::Reader {
            root: &owner.root,
            identity: &owner.identity,
        };
        link.validate()?;
        crate::service::command_catalog::authorize_compiled_identity(
            reader.root,
            reader.identity,
            "L400BNDSRV",
        )?;
        // Check job/registry ownership before provider construction.
        binder.manager.job(owner, &job.handle, false)?;
        if signatures.is_empty() || signatures.len() > 32 || signatures.len() != link.imports.len()
        {
            return Err(invalid("Directory import table length"));
        }
        let directory =
            binding_directory::Pin::capture(&reader, &link.directory, &link.directory_sha256)?;
        let mut sources = vec![];
        for entry in &directory.manifest.entries {
            let path = reader.path(&entry.reference)?;
            let (attribute, bytes, construction) = reader.capture_construction(&path, "*SRVPGM")?;
            if crate::service::filesystem::object_id(&path)? != entry.object_id
                || crate::spool::digest(&bytes) != entry.artifact_sha256
                || crate::compiler::service::contract_digest(construction.package()?.descriptor())?
                    != entry.contract_sha256
            {
                return Err(Error::VersionChanged);
            }
            sources.push(Source {
                entry: entry.clone(),
                attribute,
                descriptor: construction.package()?.descriptor().clone(),
            });
        }
        let pin = CatalogPin {
            owner,
            directory,
            sources,
            invalid: Cell::new(false),
        };
        pin.check()?;
        let mut names = std::collections::BTreeSet::new();
        for (selection, signature) in link.imports.iter().zip(signatures) {
            signature
                .validate()
                .map_err(|_| invalid("Invalid compiled RPG import"))?;
            selection.export.validate()?;
            if !names.insert(&signature.name) || !matches(&selection.export, signature) {
                return Err(invalid("Directory selection/full compiled import mismatch"));
            }
            let reference = selection.service.to_ascii_uppercase();
            let source = pin
                .sources
                .iter()
                .find(|s| s.entry.reference == reference)
                .ok_or(invalid("Selected service is outside the pinned directory"))?;
            if !source.descriptor.exports.contains(&selection.export) {
                return Err(invalid("Selected full export/version is not present"));
            }
            let image = owner.image(&reference)?;
            let artifact = Artifact::decode(image.bytes())?;
            if !binder
                .registries
                .iter()
                .any(|r| r.descriptor == artifact.descriptor && r.payload == artifact.payload)
            {
                return Err(invalid("Directory service has no trusted registration"));
            }
        }
        pin.check()?;
        let mut services = BTreeMap::new();
        let mut procedures = vec![];
        for selection in &link.imports {
            let reference = selection.service.to_ascii_uppercase();
            let service = match services.entry(reference.clone()) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => {
                    let descriptor = &pin
                        .sources
                        .iter()
                        .find(|s| s.entry.reference == reference)
                        .unwrap()
                        .descriptor;
                    e.insert(binder.bind(owner, job, &reference, descriptor)?)
                }
            };
            procedures.push(service.resolve(&selection.export)?);
        }
        pin.check()?;
        Ok(Self {
            inner: Imports::new(binder, owner, job, signatures, procedures)?,
            pin,
            catalog: catalog_lock,
        })
    }
}
impl<S> Dispatcher for DirectoryImports<'_, S> {
    fn invoke(
        &mut self,
        expected: &Signature,
        inputs: &[String],
        accept: &mut dyn FnMut(Transfer) -> Result<(), l400_rpg_frontend::Diagnostic>,
    ) -> Result<(), l400_rpg_frontend::Diagnostic> {
        let _read = self
            .catalog
            .try_read()
            .map_err(|_| client_error(Error::Busy))?;
        self.pin.check().map_err(client_error)?;
        let pin = &self.pin;
        let result = self.inner.invoke(expected, inputs, &mut |transfer| {
            pin.check().map_err(client_error)?;
            accept(transfer)
        });
        if let Err(error) = result {
            // Withhold private diagnostics as well when the directory dependency
            // was revoked/replaced while native work was in flight. Never add a
            // fallible guard after successful caller acceptance/copy-out.
            self.pin.check().map_err(client_error)?;
            return Err(error);
        }
        Ok(())
    }
}
