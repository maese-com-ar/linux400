//! Context2 over the retained caller and an explicitly supplied own linked entry.
//! No loader, Approval, connection, installed dispatch or implicit native cleanup.
#![allow(dead_code)] // Trusted embedding API; activation is deliberately separate.
use super::{Owner, invalid, owner};
use crate::{
    cobol_records::{CombinedReport, with_combined},
    service::{
        Session,
        activation::{Error, binder::cobol::Runtime},
        compile::modules,
        own_services::Job,
    },
};
use l400_rpg_frontend::cobol_records::{Context2, Program};
use std::{fs, io, os::unix::fs::MetadataExt};

pub(in crate::service) type LinkedEntry = unsafe extern "C" fn(*const *mut Context2) -> i32;

#[derive(PartialEq, Eq)]
struct Pin {
    module: modules::Snapshot,
    revision: String,
}
fn gate(session: &Session) -> io::Result<()> {
    if crate::cancellation::requested() {
        return Err(invalid("Context2 cancelled; no entry or replay"));
    }
    session.resource_owner().map_err(invalid)?;
    if crate::service::filesystem::pending(&session.context.root)? {
        return Err(invalid("Context2 catalog pending; no recovery"));
    }
    Ok(())
}
fn capture(session: &Session, reference: &str) -> io::Result<Pin> {
    gate(session)?;
    let parts = reference.split('/').collect::<Vec<_>>();
    if parts.len() != 2
        || parts[0] == "QTEMP"
        || parts
            .iter()
            .any(|p| crate::object::validate_object_name(p).is_err())
    {
        return Err(invalid("Context2 requires one permanent qualified module"));
    }
    let context = session.context.clone();
    crate::context::with_context(&context, || {
        let path = context.root.join(reference);
        let library = fs::symlink_metadata(context.root.join(parts[0]))?;
        let before = fs::symlink_metadata(&path)?;
        if !library.is_dir() || !before.is_file() || before.nlink() != 1 {
            return Err(invalid(
                "Context2 requires a regular module in a real library",
            ));
        }
        let ownership = || -> io::Result<Vec<Vec<u8>>> {
            [
                crate::object::L400_OWNER_ATTR,
                crate::object::L400_OWNER_UID_ATTR,
            ]
            .map(|key| {
                xattr::get(&path, key)?
                    .filter(|b| !b.is_empty())
                    .ok_or_else(|| invalid("Context2 module ownership missing"))
            })
            .into_iter()
            .collect()
        };
        let old = ownership()?;
        let stamp = |m: &fs::Metadata| {
            (
                m.dev(),
                m.ino(),
                m.mode(),
                m.uid(),
                m.gid(),
                m.len(),
                m.nlink(),
                m.mtime(),
                m.mtime_nsec(),
                m.ctime(),
                m.ctime_nsec(),
            )
        };
        let module = modules::capture(reference.into(), true)?;
        if module.cobol().and_then(|c| c.context2.as_ref()).is_none()
            || stamp(&before) != stamp(&fs::symlink_metadata(&path)?)
            || old != ownership()?
        {
            return Err(invalid(
                "Context2 module profile, identity or ownership changed",
            ));
        }
        gate(session)?;
        Ok(Pin {
            module,
            revision: crate::spool::digest(format!("{:?}:{old:?}", stamp(&before)).as_bytes()),
        })
    })
}

/// Metadata and a live libcob borrow, not authorization to map native bytes.
/// The module constructor is checked against the full source/config contract.
/// Compiled objects do not acquire a dependency on current source member contents.
pub(in crate::service) struct Selection<'r> {
    owner: Owner,
    namespace: (u64, u64),
    pin: Pin,
    program: Program,
    runtime: &'r Runtime,
    failed: bool,
}
impl<'r> Selection<'r> {
    pub(in crate::service) fn select(
        session: &Session,
        reference: &str,
        expected_id: &str,
        program: Program,
        runtime: &'r Runtime,
    ) -> io::Result<Self> {
        let pin = capture(session, reference)?;
        let d = pin
            .module
            .cobol()
            .ok_or_else(|| invalid("COBOL descriptor absent"))?;
        let c = d
            .context2
            .as_ref()
            .ok_or_else(|| invalid("Context2 descriptor absent"))?;
        if pin.module.object_id != expected_id
            || program.abi_version() != 2
            || c.entry != program.entry()
            || c.contract_sha256 != crate::spool::digest(program.contract())
            || c.config_sha256
                != crate::spool::digest(&serde_json::to_vec(program.config()).map_err(invalid)?)
        {
            return Err(invalid(
                "Context2 module ID/source/config/ABI contract differs",
            ));
        }
        let m = fs::symlink_metadata(&session.context.root)?;
        Ok(Self {
            owner: owner(session),
            namespace: (m.dev(), m.ino()),
            pin,
            program,
            runtime,
            failed: false,
        })
    }
    fn verify(&self, session: &Session) -> io::Result<()> {
        gate(session)?;
        let m = fs::symlink_metadata(&session.context.root)?;
        if self.failed || self.owner != owner(session) || self.namespace != (m.dev(), m.ino()) {
            return Err(invalid("Context2 closed or belongs to another job/session"));
        }
        if self.pin != capture(session, &self.pin.module.reference)? {
            return Err(invalid(
                "Context2 module/constructor/ownership is stale; no rebind",
            ));
        }
        Ok(())
    }
    /// # Safety
    /// The trusted embedding must have reviewed the OWN linked function and its
    /// exact selected module bytes/producer/dependencies as one build. Descriptor
    /// hashes do not prove that a function pointer implements that build. This API
    /// must never accept a pointer from a client, loader lookup or catalog payload.
    /// Entry must use the generated Context2 ABI synchronously on this runtime's
    /// thread, with no retention/reentry/aliasing/unwind or untracked libcob users.
    pub(in crate::service) unsafe fn invoke_linked(
        &mut self,
        session: &mut Session,
        job: &mut Job,
        entry: LinkedEntry,
    ) -> io::Result<CombinedReport<i32>> {
        self.verify(session)?;
        let context = session.context.clone();
        let result = crate::context::with_context(&context, || {
            self.runtime
                .run(&self.program.entry(), || {
                    job.with_sql(session, |sql| {
                        with_combined(&self.program, sql, |ctx| {
                            let pointer = ctx as *mut Context2;
                            // SAFETY: explicit reviewed embedding obligation above;
                            // with_combined keeps the caller's exclusive loan alive.
                            unsafe { entry(&pointer) }
                        })
                        .map_err(|e| Error::Provider(e.to_string()))
                    })
                })
                .map_err(invalid)?
                .map_err(invalid)
        });
        // A3 late check withholds the whole report. Earlier effects are retained;
        // no SQL/native rollback, cursor close, retry or runtime recreation.
        if let Err(e) = self.verify(session) {
            self.failed = true;
            return Err(e);
        }
        match result {
            Ok(report) if report.native.succeeded() => Ok(report),
            Ok(report) => {
                self.failed = true;
                Err(invalid(format!(
                    "Context2 logical return {:?}, native return {}, faults {:?}; no replay",
                    report.native.program_return, report.native.returned, report.native.faults
                )))
            }
            Err(e) => {
                self.failed = true;
                Err(e)
            }
        }
    }
    pub(in crate::service) fn close(&mut self) {
        self.failed = true;
    }
}
