//! Trusted, same-thread embedding. No serialized native approvals or runtime
//! discovery. The existing entry's Job owns this scope through native teardown.
use super::super::activation::binder::cobol::Runtime;
use super::*;

/// A trusted host factory supplies actual opaque reviews and, when COBOL is
/// present, the runtime it explicitly owns on the calling job thread. Factory
/// code is part of the reviewed embedding, never parsed from client/config data.
/// It must coordinate ALL libcob users through Runtime, keep reviewed dependency
/// modules resident, and obey the existing unsafe build/runtime obligations.
pub struct ReviewedEmbedding {
    factory: Box<dyn Fn() -> Result<ScopedReviews, Error> + Send + Sync>,
    current: std::sync::Mutex<std::sync::Weak<Provisioner>>,
    admissions: std::sync::Mutex<
        Option<
            super::super::activation::binder::imports::resources::host::admission::SharedAdmissions,
        >,
    >,
}
impl ReviewedEmbedding {
    pub fn new(factory: impl Fn() -> Result<ScopedReviews, Error> + Send + Sync + 'static) -> Self {
        Self {
            factory: Box::new(factory),
            current: std::sync::Mutex::new(std::sync::Weak::new()),
            admissions: std::sync::Mutex::new(None),
        }
    }
    /// Administrative metadata only. Caller still passes existing command and
    /// ALL/Admin gates; no active state, SQL facade or runtime ownership is lent.
    pub(in crate::service) fn metadata_provider(
        &self,
        root: &std::path::Path,
    ) -> io::Result<Option<Arc<Provisioner>>> {
        let provider = self
            .current
            .try_lock()
            .map_err(|_| invalid("Embedding metadata busy/unavailable"))?
            .upgrade();
        match provider {
            Some(p) if p.same_namespace(root).map_err(invalid)? => Ok(Some(p)),
            _ => Ok(None),
        }
    }
    pub(super) fn open(&self, root: &std::path::Path) -> io::Result<Bound> {
        let ScopedReviews {
            services,
            mut runtime,
        } = (self.factory)().map_err(invalid)?;
        let provider = services
            .bind_scoped(root, runtime.as_ref())
            .and_then(|mut p| {
                let mut shared = self
                    .admissions
                    .try_lock()
                    .map_err(|_| invalid("Embedding admission epochs busy/unavailable"))?;
                Arc::get_mut(&mut p)
                    .ok_or_else(|| invalid("New embedding provider unexpectedly shared"))?
                    .share_admissions(&mut shared);
                *self
                    .current
                    .try_lock()
                    .map_err(|_| invalid("Embedding metadata provider busy/unavailable"))? =
                    Arc::downgrade(&p);
                Ok(p)
            });
        match provider {
            Ok(provider) => Ok(Bound { provider, runtime }),
            Err(e) => {
                // Explicit construction failure before provisioning any image.
                // close itself refuses outstanding leases/calls; never retried.
                let close = runtime.as_mut().map(Runtime::close).transpose();
                match close {
                    Ok(_) => Err(e),
                    Err(c) => Err(invalid(format!(
                        "{e}; libcob close failed, quarantined: {c}"
                    ))),
                }
            }
        }
    }
}
/// Deliberately !Send through Runtime; created inside the owning thread, never
/// stored in Service/Session or transferred with the Send factory configuration.
pub struct ScopedReviews {
    services: ReviewedServices,
    runtime: Option<Runtime>,
}
impl ScopedReviews {
    pub fn new(services: ReviewedServices) -> Self {
        Self {
            services,
            runtime: None,
        }
    }
    pub fn with_cobol_runtime(services: ReviewedServices, runtime: Runtime) -> Self {
        Self {
            services,
            runtime: Some(runtime),
        }
    }
}
pub(super) struct Bound {
    pub provider: Arc<Provisioner>,
    runtime: Option<Runtime>,
}
impl Bound {
    pub fn retain(
        self,
        pending: &mut super::super::activation::binder::imports::resources::host::lifecycle::Retained,
    ) -> Result<(), Error> {
        if let Some(runtime) = self.runtime {
            pending.retain_runtime(runtime)?;
        }
        Ok(())
    }
    pub fn finish(mut self, resources_clean: bool) -> Result<(), Error> {
        if !resources_clean {
            return Err(Error::Unavailable);
        }
        // States/leases must be disposed and all images logically closed first.
        // NODELETE code remains resident; close is not dlclose or proof of unload.
        if let Some(runtime) = self.runtime.as_mut() {
            runtime.close()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
