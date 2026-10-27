//! Data-only definition closure for an explicitly supplied cold cohort.
//! Reuses actual payload validators. Never reads installed objects or history,
//! selects routing, authenticates, grants authority or performs publication.
use super::*;
use crate::scheduler::{
    Snapshot,
    registry::cohort::catalog::{Definition, Kind},
};
use std::collections::{BTreeMap, BTreeSet};

enum Payload {
    Class(Class),
    Jobd(JobDefinition),
    Routing(crate::scheduler::routing::RoutingRule, Class),
}
pub(crate) fn validate(definitions: &[Definition], state: &Snapshot) -> io::Result<()> {
    let mut values = BTreeMap::new();
    let mut ids = BTreeSet::new();
    for d in definitions {
        d.reference.validate()?;
        crate::scheduler::registry::QualifiedName::parse(&d.reference.spec)?;
        if d.payload.len() > 32768
            || crate::spool::digest(d.payload.as_bytes()) != d.reference.digest
        {
            return Err(invalid("Cohort definition bytes/digest/capacity differ"));
        }
        crate::scheduler::registry::cohort::catalog::unique_payload(d.payload.as_bytes())?;
        if values.contains_key(&d.reference.spec) || !ids.insert(&d.reference.id) {
            return Err(invalid("Duplicate cohort definition name/identity"));
        }
        let value = match d.kind {
            Kind::Class => {
                let c: Class = serde_json::from_str(&d.payload).map_err(invalid)?;
                c.validate()?;
                Payload::Class(c)
            }
            Kind::Jobd => {
                let j: JobDefinition = serde_json::from_str(&d.payload).map_err(invalid)?;
                shape(&j)?;
                Payload::Jobd(j)
            }
            Kind::Routing => {
                let (r, c) = routing::cohort_payload(d.payload.as_bytes(), d.reference.clone())?;
                Payload::Routing(r, c)
            }
        };
        values.insert(d.reference.spec.clone(), (d, value));
    }
    let get = |reference: &DefinitionRef, kind: &Kind| -> io::Result<&Payload> {
        let (d, value) = values
            .get(&reference.spec)
            .ok_or_else(|| invalid("Cohort definition dependency missing"))?;
        if d.reference != *reference || &d.kind != kind {
            return Err(invalid(
                "Cohort definition dependency type/identity/content changed",
            ));
        }
        Ok(value)
    };
    let class = |r: &DefinitionRef| -> io::Result<&Class> {
        match get(r, &Kind::Class)? {
            Payload::Class(c) => Ok(c),
            _ => unreachable!(),
        }
    };
    // Pin default queues and subsystem dependencies exactly. Legacy payloads
    // remain byte-for-byte bare/QSYS; their original absence of ID stays absent.
    let mut ancestors = BTreeMap::new();
    let mut rules = Vec::new();
    for (d, value) in values.values() {
        let previous = match value {
            Payload::Class(c) => c.previous.as_ref(),
            Payload::Jobd(j) => {
                class(&j.class)?;
                let queue = crate::scheduler::registry::canonical_name(&j.queue)?;
                let b = state
                    .catalog_queues
                    .get(queue.as_str())
                    .ok_or_else(|| invalid("Cohort JOBD default queue missing"))?;
                if j.queue_id.as_ref().is_some_and(|id| id != &b.queue_id) {
                    return Err(invalid("Cohort JOBD default queue identity changed"));
                }
                j.previous.as_ref()
            }
            Payload::Routing(r, limits) => {
                rules.push(r.clone());
                if class(&r.class)? != limits {
                    return Err(invalid("Cohort routing class payload differs"));
                }
                let name = crate::scheduler::registry::canonical_name(&r.subsystem)?;
                if state.catalog_subsystems.get(name.as_str()) != Some(&r.subsystem_id) {
                    return Err(invalid("Cohort routing subsystem identity changed"));
                }
                None
            }
        };
        if let Some(previous) = previous {
            get(previous, &d.kind)?;
            ancestors.insert(d.reference.spec.as_str(), previous.spec.as_str());
        }
    }
    crate::scheduler::routing::validate_catalog(&rules)?;
    // Each node has at most one ancestor. Iterative traversal bounds depth and
    // rejects cycles without recursive stack growth or fabricated old payloads.
    let mut complete = BTreeSet::new();
    for start in ancestors.keys() {
        let mut chain = BTreeSet::new();
        let mut current = *start;
        while !complete.contains(current) {
            if !chain.insert(current) {
                return Err(invalid("Cyclic cohort definition ancestry"));
            }
            match ancestors.get(current) {
                Some(next) => current = next,
                None => break,
            }
        }
        complete.extend(chain);
    }
    let verify = |policy: &ExecutionPolicy,
                  binding: Option<&crate::scheduler::QueueBinding>|
     -> io::Result<()> {
        let Payload::Jobd(j) = get(&policy.jobd, &Kind::Jobd)? else {
            unreachable!()
        };
        let c = class(&j.class)?;
        let mut expected = ExecutionPolicy {
            jobd: policy.jobd.clone(),
            class: j.class.clone(),
            cpu_seconds: c.cpu_seconds,
            memory_mb: c.memory_mb,
            elapsed_seconds: c.elapsed_seconds,
            run_priority: c.run_priority,
            aging_step: j.aging_step,
            routing: None,
        };
        if let Some(admitted) = &policy.routing {
            let Payload::Routing(rule, _) = get(&admitted.rule, &Kind::Routing)? else {
                unreachable!()
            };
            expected = crate::scheduler::routing::capture(
                &expected,
                rule,
                binding.ok_or_else(|| invalid("Cohort routed policy binding missing"))?,
                &admitted.data,
            )?;
        }
        if expected != *policy {
            return Err(invalid(
                "Cohort captured policy differs from exact definitions",
            ));
        }
        Ok(())
    };
    for job in state.jobs.values() {
        if let Some(policy) = &job.policy {
            verify(policy, job.binding.as_ref())?;
        }
    }
    for cursor in state.cursors.values() {
        if let Some(policy) = &cursor.template.admission.policy {
            verify(policy, cursor.binding.as_ref())?;
        }
    }
    Ok(())
}
