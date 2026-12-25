use super::*;
use crate::service::activation::binder::{
    image::{resources as images, runtime},
    imports::resources::host::admission::Candidate,
};
/// Existing opaque technical witnesses only. No Deserialize, source/hash/flag
/// constructor or unsafe approval call. Shared Arcs retain the SAME witness;
/// every job still requires its own current admission and execution authorities.
pub struct Reviews {
    c: Arc<images::Approval>,
    rpg: Arc<images::rpg::Approval>,
    runtimes: Arc<runtime::Approval>,
}
impl Reviews {
    pub fn new(
        c: images::Approval,
        rpg: images::rpg::Approval,
        runtimes: runtime::Approval,
    ) -> Self {
        Self {
            c: Arc::new(c),
            rpg: Arc::new(rpg),
            runtimes: Arc::new(runtimes),
        }
    }
}
/// Metadata for explicit publication, never native review/admission/installation.
pub struct Declarations {
    pub step: Vec<u8>,
    pub c: Vec<u8>,
    pub rpg: Vec<u8>,
}
/// Actual namespace-pinned host factory and application metadata. Publication,
/// administrative admission and installed execution remain separate operations.
pub struct HostSet {
    pub embedding: ReviewedEmbedding,
    pub c_program: Program,
    pub rpg_program: Program,
}
impl Built {
    pub fn declarations(&self, reviews: &Reviews) -> Result<Declarations, Error> {
        self.prepared.step.verify()?;
        Ok(Declarations {
            step: self.prepared.step.artifact.clone(),
            c: images::Image::reviewed_artifact(&reviews.c, &self.c, &self.prepared.c)?,
            rpg: images::rpg::Image::reviewed_artifact(
                &reviews.rpg,
                &reviews.runtimes,
                &self.rpg,
                &self.prepared.rpg,
            )?,
        })
    }
    /// Concrete C+RPG+linked STEP host factory. Native images are NOT mapped;
    /// approvals are supplied by trusted review and never created by this code.
    /// Root objects must already contain their exact declarations and real IDs.
    /// COBOL's live-generation declaration is deliberately not forged here.
    pub fn into_host_set(self, reviews: Reviews) -> Result<HostSet, Error> {
        let declarations = self.declarations(&reviews)?;
        let step = self.prepared.step.clone();
        let cp = catalog::Pin::capture(&step.root, &step.identity, C_ROOT, &declarations.c)?;
        let rp = catalog::Pin::capture(&step.root, &step.identity, RPG_ROOT, &declarations.rpg)?;
        let cbytes = self.c.bytes()?;
        let rbytes = self.rpg.bytes()?;
        let cconfig = self.prepared.c.clone();
        let rconfig = self.prepared.rpg.clone();
        let c_program =
            Program::from_service(C_ROOT.into(), cp.object_id.clone(), &declarations.c, "RUN")?;
        let rpg_program = Program::from_service(
            RPG_ROOT.into(),
            rp.object_id.clone(),
            &declarations.rpg,
            "RUN",
        )?;
        let embedding = ReviewedEmbedding::new(move || {
            step.verify()?;
            cp.verify()?;
            rp.verify()?;
            let c = Candidate::c_shared(
                C_ROOT.into(),
                cp.object_id.clone(),
                reviews.c.clone(),
                build::native_image::Bundle::decode(&cbytes)?,
                cconfig.clone(),
            )?;
            let rpg = Candidate::rpg_shared(
                RPG_ROOT.into(),
                rp.object_id.clone(),
                reviews.rpg.clone(),
                reviews.runtimes.clone(),
                build::rpg::image::Bundle::decode(&rbytes)?,
                rconfig.clone(),
            )?;
            let leaf = Candidate::rust(STEP.into(), step.object_id.clone(), step::registry)?;
            let mut services = ReviewedServices::new(vec![leaf, c, rpg])?;
            services.expected_namespace = Some((step.root.clone(), step.namespace));
            Ok(ScopedReviews::new(services))
        });
        Ok(HostSet {
            embedding,
            c_program,
            rpg_program,
        })
    }
}

/// A live caller-owned libcob scope is returned on preflight failure. Never
/// tidy, recreate a generation or replay effects in this preparation API.
pub struct CobolScopeFailure {
    pub error: Error,
    pub runtime: crate::service::activation::binder::cobol::Runtime,
}
impl Built {
    /// Exact late-bound metadata, no image mapping. Requires the real reviewed
    /// resident closure and live generation, never a fabricated generation ID.
    pub fn cobol_declaration(
        &self,
        approval: &images::cobol::Approval,
        runtimes: &runtime::Approval,
        scope: &crate::service::activation::binder::cobol::Runtime,
    ) -> Result<Vec<u8>, Error> {
        self.prepared.step.verify()?;
        images::cobol::Image::reviewed_artifact(
            approval,
            runtimes,
            scope,
            &self.cobol,
            &self.prepared.cobol,
        )
    }
    /// Concrete COBOL+STEP scope for an embedding that ALREADY owns its Runtime.
    /// No init/tidy, catalog writes or native entry here. Owner stays available
    /// on any failure; installed host must explicitly handle that ownership.
    pub fn into_cobol_scope(
        self,
        approval: images::cobol::Approval,
        runtimes: runtime::Approval,
        scope: crate::service::activation::binder::cobol::Runtime,
    ) -> Result<ScopedReviews, CobolScopeFailure> {
        let result = (|| {
            let declaration = self.cobol_declaration(&approval, &runtimes, &scope)?;
            let step = self.prepared.step;
            let root = catalog::Pin::capture(&step.root, &step.identity, COBOL_ROOT, &declaration)?;
            let leaf = Candidate::rust(STEP.into(), step.object_id.clone(), step::registry)?;
            let cobol = Candidate::cobol(
                COBOL_ROOT.into(),
                root.object_id,
                approval,
                runtimes,
                &scope,
                self.cobol,
                self.prepared.cobol,
            )?;
            let mut services = ReviewedServices::new(vec![leaf, cobol])?;
            services.expected_namespace = Some((step.root, step.namespace));
            Ok(services)
        })();
        match result {
            Ok(services) => Ok(ScopedReviews::with_cobol_runtime(services, scope)),
            Err(error) => Err(CobolScopeFailure {
                error,
                runtime: scope,
            }),
        }
    }
}
