//! Authenticated explicit plan/confirm retention, under the existing catalog lock.
use super::*;
use std::collections::BTreeSet;
impl Manager {
    pub(super) fn retention(
        &self,
        store: &mut Store,
        queue_id: &str,
        actor: Actor,
        fields: &BTreeMap<String, String>,
    ) -> io::Result<Response> {
        if required(fields, "OBJID")? != queue_id {
            return Err(invalid("Reviewed message queue identity changed"));
        }
        let keep = required(fields, "KEEP")?.parse::<u8>().map_err(invalid)?;
        if keep > 64 {
            return Err(invalid("KEEP requires0..64 attended messages"));
        }
        let operation = required(fields, "OP")?;
        if !matches!(operation, "*PLAN" | "*APPLY") {
            return Err(invalid("OP requires *PLAN or *APPLY"));
        }
        if operation == "*PLAN"
            && ["PLAN", "KEY", "CONFIRM"]
                .iter()
                .any(|k| fields.contains_key(*k))
        {
            return Err(invalid(
                "Plan does not accept apply confirmation or idempotency fields",
            ));
        }
        // store is already held, as in single-message removal. Delivery admission
        // needs that store too, so selection and atomic commit cannot race a wait.
        let deliveries = self
            .deliveries
            .lock()
            .map_err(|_| invalid("Message delivery state unavailable"))?;
        let blocked = deliveries
            .iter()
            .filter(|((id, _), count)| id == queue_id && **count > 0)
            .map(|((_, n), _)| *n)
            .collect::<BTreeSet<_>>();
        if operation == "*PLAN" {
            let plan = store.plan_retention(queue_id, keep, &actor, &blocked)?;
            let numbers = plan
                .numbers
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(" ");
            return Ok(table(
                &[
                    "QUEUE_ID",
                    "KEEP",
                    "PLAN",
                    "STATE",
                    "REMOVE_COUNT",
                    "NUMBERS",
                    "PROTECTED",
                    "ATTENDED",
                    "RETIRED_AVAILABLE",
                ],
                vec![vec![
                    queue_id.into(),
                    keep.to_string(),
                    plan.digest,
                    "PLANNED".into(),
                    plan.numbers.len().to_string(),
                    numbers,
                    plan.protected.to_string(),
                    plan.attended.to_string(),
                    plan.retired_available.to_string(),
                ]],
            ));
        }
        if required(fields, "CONFIRM")? != "*YES" {
            return Err(invalid("CONFIRM(*YES) required for reviewed retention"));
        }
        let digest = required(fields, "PLAN")?;
        let result = store.apply_retention(
            queue_id,
            keep,
            actor,
            required(fields, "KEY")?,
            digest,
            &blocked,
        )?;
        let (state, numbers) =
            result.map_or_else(|| ("NO_CHANGE", vec![]), |d| ("RECORDED", d.numbers));
        Ok(table(
            &[
                "QUEUE_ID",
                "KEEP",
                "PLAN",
                "STATE",
                "REMOVE_COUNT",
                "NUMBERS",
            ],
            vec![vec![
                queue_id.into(),
                keep.to_string(),
                digest.into(),
                state.into(),
                numbers.len().to_string(),
                numbers
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(" "),
            ]],
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth_granular::Grant;
    #[test]
    fn plans_apply_and_retries_reauthorize_protect_live_delivery_and_pin_queue_identity() {
        let (root, path, manager, sender, operator, catalog) = super::super::tests::fixture();
        crate::context::with_context(&sender.context, || {
            let grant = |authority| {
                super::super::super::authority::fixture_grant(
                    root.path(),
                    &path,
                    operator.peer.uid,
                    &operator.context.identity.profile,
                    Grant::legacy(authority),
                )
                .unwrap()
            };
            let queue = "synthetic-inquiry-queue";
            let plan_args = format!("MSGQ(QSYS/FIXTURE) OP(*PLAN) KEEP(1) OBJID({queue})");
            let before = std::fs::read(root.path().join(".messages/state.json")).unwrap();
            assert!(
                manager
                    .execute(&operator, "L400RTNMSG", &plan_args, &catalog, None)
                    .is_err()
            );
            assert_eq!(
                std::fs::read(root.path().join(".messages/state.json")).unwrap(),
                before
            );
            grant(L400Authority::All);
            let actor = Actor {
                uid: operator.peer.uid,
                profile: operator.context.identity.profile.clone(),
                job: operator.job_id.clone(),
            };
            let mut ids = vec![];
            {
                let mut store = manager.store().unwrap();
                for i in 0..3 {
                    let m = store
                        .send_typed(
                            queue,
                            actor.clone(),
                            &format!("send-{i}"),
                            "synthetic-private",
                            Kind::Informational,
                        )
                        .unwrap();
                    store
                        .acknowledge(queue, m.number, actor.clone(), &format!("ack-{i}"))
                        .unwrap();
                    ids.push(m.number);
                }
            }
            let delivery = manager.protect_delivery(queue, ids[0]).unwrap();
            let plan = manager
                .execute(&operator, "L400RTNMSG", &plan_args, &catalog, None)
                .unwrap();
            let row = &plan.tables[0].rows[0];
            assert_eq!(row[4].as_deref(), Some("1"));
            assert_eq!(row[5].as_deref(), Some(ids[1].to_string().as_str()));
            assert_eq!(row[6].as_deref(), Some("1"));
            let digest = row[2].clone().unwrap();
            let apply = format!(
                "MSGQ(QSYS/FIXTURE) OP(*APPLY) KEEP(1) OBJID({queue}) PLAN({digest}) KEY(batch) CONFIRM(*YES)"
            );
            let response = manager
                .execute(&operator, "L400RTNMSG", &apply, &catalog, None)
                .unwrap();
            assert_eq!(response.tables[0].rows[0][3].as_deref(), Some("RECORDED"));
            assert!(manager.store().unwrap().get(ids[0]).unwrap().is_some());
            assert!(manager.store().unwrap().get(ids[1]).unwrap().is_none());
            assert!(manager.store().unwrap().get(ids[2]).unwrap().is_some());
            drop(delivery);
            assert!(
                manager
                    .execute(&operator, "L400RTNMSG", &apply, &catalog, None)
                    .is_ok()
            );
            grant(L400Authority::Change);
            let before = std::fs::read(root.path().join(".messages/state.json")).unwrap();
            assert!(
                manager
                    .execute(&operator, "L400RTNMSG", &apply, &catalog, None)
                    .is_err()
            );
            assert_eq!(
                std::fs::read(root.path().join(".messages/state.json")).unwrap(),
                before
            );
            grant(L400Authority::All);
            assert!(
                manager
                    .execute(&operator, "L400RTNMSG", &apply, &catalog, None)
                    .is_ok()
            );
            xattr::set(&path, object::L400_ID_ATTR, b"replacement").unwrap();
            assert!(
                manager
                    .execute(&operator, "L400RTNMSG", &apply, &catalog, None)
                    .is_err()
            );
            assert!(
                manager
                    .execute(&operator, "L400RTNMSG", &plan_args, &catalog, None)
                    .is_err()
            );
            assert_eq!(
                std::fs::read(root.path().join(".messages/state.json")).unwrap(),
                before
            );
        });
    }
}
