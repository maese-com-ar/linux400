//! Authenticated explicit plan/confirm retention, under the existing catalog lock.
use super::*;
use crate::messaging::RetentionPolicy;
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
        let before_ack_ms = fields
            .get("BEFORE")
            .map(|v| {
                if v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(invalid("BEFORE requires unsigned UNIX milliseconds of ACK"));
                }
                v.parse::<u64>().map_err(invalid)
            })
            .transpose()?;
        let policy = RetentionPolicy {
            keep,
            before_ack_ms,
        };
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
            let plan = store.plan_retention_policy(queue_id, policy, &actor, &blocked)?;
            let numbers = plan
                .numbers
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(" ");
            let mut response = table(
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
            );
            if let Some(cutoff) = plan.before_ack_ms {
                response.tables[0]
                    .columns
                    .extend(["BEFORE_ACK_MS".into(), "UNKNOWN_TIME".into()]);
                response.tables[0].rows[0].extend([
                    Some(cutoff.to_string()),
                    Some(plan.unknown_time.to_string()),
                ]);
                response.message = response.tables[0].display();
            }
            return Ok(response);
        }
        if required(fields, "CONFIRM")? != "*YES" {
            return Err(invalid("CONFIRM(*YES) required for reviewed retention"));
        }
        let digest = required(fields, "PLAN")?;
        let result = store.apply_retention_policy(
            queue_id,
            policy,
            actor,
            required(fields, "KEY")?,
            digest,
            &blocked,
        )?;
        let (state, numbers) =
            result.map_or_else(|| ("NO_CHANGE", vec![]), |d| ("RECORDED", d.numbers));
        let mut response = table(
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
        );
        if let Some(cutoff) = before_ack_ms {
            response.tables[0].columns.push("BEFORE_ACK_MS".into());
            response.tables[0].rows[0].push(Some(cutoff.to_string()));
            response.message = response.tables[0].display();
        }
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth_granular::Grant;
    #[test]
    fn timed_boundary_delivery_changes_and_retries_reauthorize_before_any_effect() {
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
            grant(L400Authority::All);
            let queue = "synthetic-inquiry-queue";
            let actor = Actor {
                uid: operator.peer.uid,
                profile: operator.context.identity.profile.clone(),
                job: operator.job_id.clone(),
            };
            let (number, time) = {
                let mut store = manager.store().unwrap();
                let number = store
                    .send_typed(
                        queue,
                        actor.clone(),
                        "timed",
                        "synthetic-private",
                        Kind::Informational,
                    )
                    .unwrap()
                    .number;
                let message = store
                    .acknowledge(queue, number, actor, "ack-timed")
                    .unwrap();
                (number, message.acknowledged_at_ms.unwrap())
            };
            let before = std::fs::read(root.path().join(".messages/state.json")).unwrap();
            for invalid_before in ["", "+1", "-1", "1.5", "18446744073709551616"] {
                assert!(manager.execute(&operator,"L400RTNMSG",&format!("MSGQ(QSYS/FIXTURE) OP(*PLAN) KEEP(0) OBJID({queue}) BEFORE({invalid_before})"),&catalog,None).is_err());
                assert_eq!(
                    std::fs::read(root.path().join(".messages/state.json")).unwrap(),
                    before
                );
            }
            let plan = |cutoff| {
                manager
                    .execute(
                        &operator,
                        "L400RTNMSG",
                        &format!(
                            "MSGQ(QSYS/FIXTURE) OP(*PLAN) KEEP(0) OBJID({queue}) BEFORE({cutoff})"
                        ),
                        &catalog,
                        None,
                    )
                    .unwrap()
            };
            let boundary = plan(time);
            assert_eq!(boundary.tables[0].rows[0][4].as_deref(), Some("0"));
            let eligible = plan(time + 1);
            assert!(
                eligible.message.contains("BEFORE_ACK_MS")
                    && eligible.message.contains("UNKNOWN_TIME")
            );
            let row = &eligible.tables[0].rows[0];
            assert_eq!(row[4].as_deref(), Some("1"));
            assert_eq!(row[10].as_deref(), Some("0"));
            let digest = row[2].as_ref().unwrap();
            let apply = format!(
                "MSGQ(QSYS/FIXTURE) OP(*APPLY) KEEP(0) BEFORE({}) OBJID({queue}) PLAN({digest}) KEY(timed-batch) CONFIRM(*YES)",
                time + 1
            );
            let delivery = manager.protect_delivery(queue, number).unwrap();
            assert!(
                manager
                    .execute(&operator, "L400RTNMSG", &apply, &catalog, None)
                    .is_err()
            );
            assert_eq!(
                std::fs::read(root.path().join(".messages/state.json")).unwrap(),
                before
            );
            drop(delivery);
            let response = manager
                .execute(&operator, "L400RTNMSG", &apply, &catalog, None)
                .unwrap();
            assert_eq!(response.tables[0].rows[0][3].as_deref(), Some("RECORDED"));
            assert!(response.message.contains("BEFORE_ACK_MS"));
            assert_eq!(
                manager
                    .store()
                    .unwrap()
                    .retired(number)
                    .unwrap()
                    .unwrap()
                    .acknowledged_at_ms,
                Some(time)
            );
            let recorded = std::fs::read(root.path().join(".messages/state.json")).unwrap();
            grant(L400Authority::Change);
            assert!(
                manager
                    .execute(&operator, "L400RTNMSG", &apply, &catalog, None)
                    .is_err()
            );
            assert_eq!(
                std::fs::read(root.path().join(".messages/state.json")).unwrap(),
                recorded
            );
            grant(L400Authority::All);
            assert!(
                manager
                    .execute(&operator, "L400RTNMSG", &apply, &catalog, None)
                    .is_ok()
            );
            assert_eq!(
                std::fs::read(root.path().join(".messages/state.json")).unwrap(),
                recorded
            );
        });
    }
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
