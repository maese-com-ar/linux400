//! Read-only original-scoped inspection. Fixtures are new and owned.
use super::*;
use std::sync::atomic::AtomicBool;

struct Fixture {
    outer: tempfile::TempDir,
    root: PathBuf,
    service: Option<Service>,
    session: Option<Session>,
}
impl Fixture {
    fn new() -> Self {
        let outer = tempfile::tempdir().unwrap();
        let root = outer.path().join("root");
        private_directory(&root).unwrap();
        let service = Service::bind(&root, &outer.path().join("s")).unwrap();
        let (channel, _peer) = UnixStream::pair().unwrap();
        let session = Session::create_with_lifetime(
            &root,
            peer_credentials(&channel).unwrap(),
            None,
            service.lifetime_owner.lease().unwrap(),
        )
        .unwrap();
        let fixture = Self {
            outer,
            root,
            service: Some(service),
            session: Some(session),
        };
        fixture.scope(|| {
            for name in ["QSYS", "QGPL"] {
                if !fixture.root.join(name).exists() {
                    crate::object::create_library(&fixture.root, name).unwrap();
                }
            }
            let path = fixture.path();
            fs::write(&path, b"original payload").unwrap();
            crate::object::catalog_object(&path, "*PGM", Some("NATIVE"), Some("old")).unwrap();
            xattr::set(&path, crate::object::L400_CHANGED_ATTR, b"1").unwrap();
        });
        fixture
    }
    fn path(&self) -> PathBuf {
        self.root.join("QGPL/NOTE")
    }
    fn scope<T>(&self, run: impl FnOnce() -> T) -> T {
        let session = self.session.as_ref().unwrap();
        crate::storage::with_runtime_lifetime(&session.lifetime, || {
            crate::context::with_context(&session.context, run)
        })
        .unwrap()
    }
    fn change(&self) -> io::Result<()> {
        let session = self.session.as_ref().unwrap();
        let id = filesystem::object_id(&self.path())?;
        crate::storage::with_runtime_lifetime(&session.lifetime, || {
            crate::context::with_context(&session.context, || {
                filesystem::change_text_as_original(&self.root, &self.path(), &id, "QGPL", "new")
            })
        })?
    }
    fn observed(
        &self,
        stage: &'static str,
        observer: impl FnOnce() -> io::Result<()> + 'static,
    ) -> io::Result<()> {
        filesystem::with_attribute_observer(stage, observer, || self.change())
    }
    fn files(&self, audit: bool) -> Vec<(PathBuf, Vec<u8>)> {
        let mut files = fs::read_dir(self.root.join(if audit {
            ".catalog-audit"
        } else {
            ".catalog-pending"
        }))
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let bytes = fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect::<Vec<_>>();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        files
    }
    fn text(&self) -> Vec<u8> {
        xattr::get(self.path(), crate::object::L400_TEXT_ATTR)
            .unwrap()
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.session.take();
        self.service.take();
        crate::storage::close_sled_under(&self.root).unwrap();
    }
}

use filesystem::{
    Attribute, CatalogIdentity, Decision, Delivery, DispositionBlocker, Inspection, Location,
    Match, Provenance, RecordedIdentity, Relation, Sample, Snapshot, Status,
};
impl Fixture {
    fn retain(&self, stage: &'static str) {
        assert!(
            self.observed(stage, || Err(io::Error::other(
                "synthetic retained producer boundary"
            )))
            .is_err()
        );
    }
    fn name(&self) -> std::ffi::OsString {
        self.files(false)
            .into_iter()
            .chain(self.files(true))
            .next()
            .unwrap()
            .0
            .file_name()
            .unwrap()
            .into()
    }
    fn inspect(&self, name: &std::ffi::OsStr) -> io::Result<Inspection> {
        let session = self.session.as_ref().unwrap();
        let id = filesystem::object_id(&self.path())?;
        crate::storage::with_runtime_lifetime(&session.lifetime, || {
            crate::context::with_context(&session.context, || {
                filesystem::inspect_retained_attributes(&self.root, &self.path(), &id, "QGPL", name)
            })
        })?
    }
    fn pending_path(&self) -> PathBuf {
        self.files(false)
            .into_iter()
            .find(|(p, _)| p.extension().is_some_and(|e| e == "json"))
            .unwrap()
            .0
    }
    fn change_record(&self, update: impl FnOnce(&mut serde_json::Value)) {
        let path = self.pending_path();
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        update(&mut value);
        fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
    }
    fn policy(result: &Inspection) {
        assert_eq!(result.decision, Decision::RetainOnly);
        assert_eq!(result.provenance, Provenance::NotAttested);
        assert_eq!(result.delivery, Delivery::NotRecorded);
        assert_eq!(result.catalog_identity, CatalogIdentity::NotRecorded);
        assert_eq!(result.snapshot, Snapshot::NonAtomic);
    }
    fn sample(result: &Inspection, location: Location, expected: Sample) {
        Self::policy(result);
        println!("READONLY_INTENT_SAMPLE {result:?}");
        let entry = result
            .entries
            .iter()
            .find(|entry| entry.location == location)
            .unwrap();
        assert!(
            matches!(&entry.status,Status::Observed{sample,..} if *sample==expected),
            "{result:?}"
        );
    }
    fn status(result: &Inspection, location: Location, expected: Status) {
        Self::policy(result);
        assert_eq!(
            result
                .entries
                .iter()
                .find(|e| e.location == location)
                .unwrap()
                .status,
            expected
        );
    }
    fn state(&self) -> serde_json::Value {
        let files = self
            .files(false)
            .into_iter()
            .chain(self.files(true))
            .map(|(path, bytes)| {
                let m = fs::symlink_metadata(&path).unwrap();
                serde_json::json!([
                    path,
                    bytes,
                    m.dev(),
                    m.ino(),
                    m.mode(),
                    m.nlink(),
                    m.mtime(),
                    m.mtime_nsec(),
                    m.ctime(),
                    m.ctime_nsec()
                ])
            })
            .collect::<Vec<_>>();
        let mut attrs = xattr::list(self.path())
            .unwrap()
            .map(|key| {
                let value = xattr::get(self.path(), &key).unwrap();
                (key.to_string_lossy().into_owned(), value)
            })
            .collect::<Vec<_>>();
        attrs.sort();
        serde_json::json!({"files":files,"attributes":attrs,"payload":fs::read(self.path()).unwrap()})
    }
}

#[test]
fn use_only_inspection_samples_before_without_mutating_files_or_attributes() {
    let f = Fixture::new();
    f.retain("intent_published");
    let name = f.name();
    let profile = f.session.as_ref().unwrap().context.identity.profile.clone();
    for path in [f.path(), f.root.join("QGPL")] {
        xattr::set(&path, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
        crate::auth::set_object_authorities(
            &path,
            &std::collections::HashMap::from([(profile.clone(), crate::auth::L400Authority::Use)]),
        )
        .unwrap();
    }
    let before = f.state();
    let result = f.inspect(&name).unwrap();
    Fixture::sample(&result, Location::Pending, Sample::BeforeObserved);
    assert_eq!(before, f.state());
    assert!(f.change().is_err());
    assert_eq!(before, f.state());
}

#[test]
fn partial_actual_effect_is_mixed_not_a_completion_receipt() {
    let f = Fixture::new();
    f.retain("written");
    let result = f.inspect(&f.name()).unwrap();
    Fixture::sample(&result, Location::Pending, Sample::MixedObserved);
    let Status::Observed { attributes, .. } = &result.entries[0].status else {
        panic!("{result:?}")
    };
    assert!(
        attributes
            .iter()
            .any(|a| a.name == Attribute::Changed && a.observation == Match::Planned)
    );
    assert!(
        attributes
            .iter()
            .any(|a| a.name == Attribute::Text && a.observation == Match::Before)
    );
}

#[test]
fn planned_values_and_audit_absence_do_not_attest_effects_or_delivery() {
    let f = Fixture::new();
    f.retain("effect_synced");
    let result = f.inspect(&f.name()).unwrap();
    Fixture::sample(&result, Location::Pending, Sample::PlannedObserved);
    Fixture::status(&result, Location::Audit, Status::Missing);
    assert_eq!(result.relation, Relation::SingleRecordedPlan);
}

#[test]
fn audit_only_remains_retain_only_and_delivery_not_recorded() {
    let f = Fixture::new();
    f.retain("intent_removed");
    let before = f.state();
    let result = f.inspect(&f.name()).unwrap();
    Fixture::status(&result, Location::Pending, Status::Missing);
    Fixture::sample(&result, Location::Audit, Sample::PlannedObserved);
    assert_eq!(before, f.state());
}

#[test]
fn agreement_of_pending_and_audit_is_only_recorded_plan_agreement() {
    let f = Fixture::new();
    f.retain("audit_published");
    let result = f.inspect(&f.name()).unwrap();
    assert_eq!(result.relation, Relation::RecordedPlansAgree);
    Fixture::sample(&result, Location::Pending, Sample::PlannedObserved);
    Fixture::sample(&result, Location::Audit, Sample::PlannedObserved);
}

#[test]
fn conflicting_companion_plans_are_exposed_without_selecting_one() {
    let f = Fixture::new();
    f.retain("audit_published");
    let (path, bytes) = f.files(true).pop().unwrap();
    let mut record: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    record["actions"][0]["values"][crate::object::L400_TEXT_ATTR] =
        serde_json::json!(b"other".to_vec());
    fs::write(path, serde_json::to_vec(&record).unwrap()).unwrap();
    let before = f.state();
    let result = f.inspect(&f.name()).unwrap();
    Fixture::policy(&result);
    assert_eq!(result.relation, Relation::ConflictingRecordedPlans);
    assert_eq!(before, f.state());
}

#[test]
fn identical_before_and_plan_are_indistinguishable_even_if_current_matches() {
    let f = Fixture::new();
    xattr::set(f.path(), filesystem::ID_ATTR, b"existing-id").unwrap();
    f.retain("intent_published");
    let mut values = serde_json::Value::Null;
    f.change_record(|record| {
        record["actions"][0]["before"] = record["actions"][0]["values"].clone();
        values = record["actions"][0]["values"].clone();
    });
    for (key, value) in values.as_object().unwrap() {
        let bytes = serde_json::from_value::<Vec<u8>>(value.clone()).unwrap();
        xattr::set(f.path(), key, &bytes).unwrap();
    }
    let result = f.inspect(&f.name()).unwrap();
    Fixture::sample(&result, Location::Pending, Sample::Indistinguishable);
}

#[test]
fn different_current_data_is_not_repaired_or_called_planned() {
    let f = Fixture::new();
    f.retain("effect_synced");
    xattr::set(
        f.path(),
        crate::object::L400_TEXT_ATTR,
        b"external later value",
    )
    .unwrap();
    let before = f.state();
    let result = f.inspect(&f.name()).unwrap();
    Fixture::sample(&result, Location::Pending, Sample::DifferentObserved);
    assert_eq!(before, f.state());
}

#[test]
fn pending_and_audit_temporaries_keep_their_distinct_uncommitted_locations() {
    for (stage, location, sample) in [
        (
            "intent_before_rename",
            Location::PendingTemporary,
            Sample::BeforeObserved,
        ),
        (
            "audit_before_rename",
            Location::AuditTemporary,
            Sample::PlannedObserved,
        ),
    ] {
        let f = Fixture::new();
        f.retain(stage);
        let name = f
            .files(location == Location::AuditTemporary)
            .into_iter()
            .find(|(p, _)| p.extension().is_some_and(|e| e == "tmp"))
            .unwrap()
            .0
            .file_name()
            .unwrap()
            .to_os_string();
        let before = f.state();
        let result = f.inspect(&name).unwrap();
        Fixture::sample(&result, location, sample);
        Fixture::status(&result, Location::Audit, Status::Missing);
        assert_eq!(before, f.state());
    }
}

#[test]
fn missing_records_never_mean_namespace_empty_or_completed() {
    let f = Fixture::new();
    let result = f
        .inspect(std::ffi::OsStr::new(
            "00000000000000000000000000000000.json",
        ))
        .unwrap();
    Fixture::policy(&result);
    assert_eq!(result.entries.len(), 4);
    assert!(result.entries.iter().all(|e| e.status == Status::Missing));
    assert_eq!(result.relation, Relation::NotComparable);
}

#[test]
fn opaque_or_traversal_names_are_not_opened_or_normalized_into_record_ids() {
    let f = Fixture::new();
    let before = f.state();
    for name in [
        "unknown.bin",
        "../00000000000000000000000000000000.json",
        "not-a-journal.tmp",
    ] {
        let opened = Arc::new(AtomicBool::new(false));
        let flag = opened.clone();
        let result = filesystem::with_attribute_observer(
            "inspection_opened",
            move || {
                flag.store(true, std::sync::atomic::Ordering::Release);
                Ok(())
            },
            || f.inspect(std::ffi::OsStr::new(name)),
        )
        .unwrap();
        Fixture::policy(&result);
        assert!(result.opaque_name);
        assert!(result.entries.is_empty());
        assert!(!opened.load(std::sync::atomic::Ordering::Acquire));
    }
    assert_eq!(before, f.state());
}

#[test]
fn malformed_json_and_duplicate_root_keys_are_not_repaired() {
    for duplicate in [false, true] {
        let f = Fixture::new();
        f.retain("intent_published");
        let path = f.pending_path();
        let bytes = fs::read(&path).unwrap();
        let changed = if duplicate {
            String::from_utf8(bytes)
                .unwrap()
                .replacen("\"version\":3", "\"version\":3,\"version\":3", 1)
                .into_bytes()
        } else {
            b"{".to_vec()
        };
        fs::write(&path, changed).unwrap();
        let before = f.state();
        let result = f.inspect(&f.name()).unwrap();
        Fixture::status(&result, Location::Pending, Status::Malformed);
        assert_eq!(before, f.state());
    }
}

#[test]
fn duplicate_attribute_keys_are_rejected_instead_of_last_value_wins() {
    let f = Fixture::new();
    f.retain("intent_published");
    let path = f.pending_path();
    let text = String::from_utf8(fs::read(&path).unwrap()).unwrap();
    let key = format!("\"{}\":[110,101,119]", crate::object::L400_TEXT_ATTR);
    assert!(text.contains(&key));
    let changed = text.replacen(&key, &format!("{key},{key}"), 1);
    fs::write(path, changed).unwrap();
    let result = f.inspect(&f.name()).unwrap();
    Fixture::status(&result, Location::Pending, Status::Malformed);
}

#[test]
fn unknown_root_identity_and_action_fields_are_rejected_strictly() {
    for level in 0..3 {
        let f = Fixture::new();
        f.retain("intent_published");
        f.change_record(|record| match level {
            0 => record["approved"] = true.into(),
            1 => record["actions"][0]["identity"]["approved"] = true.into(),
            _ => record["actions"][0]["approved"] = true.into(),
        });
        let result = f.inspect(&f.name()).unwrap();
        Fixture::status(&result, Location::Pending, Status::Malformed);
    }
}

#[test]
fn unsupported_command_phase_id_and_attribute_plans_remain_unusable() {
    for variant in 0..5 {
        let f = Fixture::new();
        f.retain("intent_published");
        f.change_record(|record| match variant {
            0 => record["command"] = "GRTOBJAUT".into(),
            1 => record["next"] = 1.into(),
            2 => record["id"] = "ffffffffffffffffffffffffffffffff".into(),
            3 => {
                record["actions"][0]["values"]["user.l400.auth"] = serde_json::json!([65]);
                record["actions"][0]["before"]["user.l400.auth"] = serde_json::Value::Null;
            }
            _ => {
                record["actions"][0]["values"][crate::object::L400_TEXT_ATTR] =
                    serde_json::Value::Null
            }
        });
        let result = f.inspect(&f.name()).unwrap();
        Fixture::status(&result, Location::Pending, Status::UnsupportedProducer);
    }
}

#[test]
fn recorded_foreign_path_and_identity_do_not_select_or_adopt_another_object() {
    for identity in [false, true] {
        let f = Fixture::new();
        f.retain("intent_published");
        f.change_record(|record| {
            if identity {
                record["actions"][0]["identity"]["inode"] = 0.into();
            } else {
                record["actions"][0]["path"] = "../foreign-object".into();
            }
        });
        let result = f.inspect(&f.name()).unwrap();
        Fixture::status(
            &result,
            Location::Pending,
            if identity {
                Status::IdentityMismatch
            } else {
                Status::ForeignTarget
            },
        );
    }
}

#[test]
fn foreign_actor_job_or_profile_does_not_expose_payloads_in_summary() {
    for actor in 0..3 {
        let f = Fixture::new();
        f.retain("intent_published");
        f.change_record(|record| {
            match actor {
                0 => record["actor_uid"] = u32::MAX.into(),
                1 => record["profile"] = "PRIVATE_OTHER_ACTOR".into(),
                _ => record["job"] = "ffffffffffffffffffffffffffffffff".into(),
            };
            record["actions"][0]["values"][crate::object::L400_TEXT_ATTR] =
                serde_json::json!(b"PRIVATE_PAYLOAD_SHOULD_NOT_APPEAR".to_vec());
        });
        let result = f.inspect(&f.name()).unwrap();
        Fixture::status(&result, Location::Pending, Status::ForeignActor);
        assert!(!result.summary().contains("PRIVATE_"));
    }
}

#[test]
fn unsafe_symlink_hardlink_directory_fifo_and_oversized_records_are_not_read() {
    use std::os::unix::ffi::OsStrExt;
    for kind in 0..5 {
        let f = Fixture::new();
        f.retain("intent_published");
        let name = f.name();
        let path = f.pending_path();
        match kind {
            0 => {
                let target = f.outer.path().join("outside-record");
                fs::write(&target, b"not authorized as a record").unwrap();
                fs::remove_file(&path).unwrap();
                std::os::unix::fs::symlink(target, &path).unwrap();
            }
            1 => {
                fs::hard_link(&path, f.outer.path().join("linked-record")).unwrap();
            }
            2 => {
                fs::remove_file(&path).unwrap();
                fs::create_dir(&path).unwrap();
            }
            3 => {
                fs::remove_file(&path).unwrap();
                let c = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
                assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
            }
            _ => {
                std::fs::OpenOptions::new()
                    .write(true)
                    .open(&path)
                    .unwrap()
                    .set_len(1_000_001)
                    .unwrap();
            }
        }
        let result = f.inspect(&name).unwrap();
        Fixture::status(&result, Location::Pending, Status::UnsafeFile);
    }
}

#[test]
fn revocation_and_cancellation_do_not_return_inspection_data() {
    let f = Fixture::new();
    f.retain("intent_published");
    let before = f.state();
    let name = f.name();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(f.inspect(&name).is_err())
    });
    assert_eq!(before, f.state());
    let path = f.path();
    let profile = f.session.as_ref().unwrap().context.identity.profile.clone();
    xattr::set(&path, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
    crate::auth::set_object_authorities(
        &path,
        &std::collections::HashMap::from([(profile.clone(), crate::auth::L400Authority::Use)]),
    )
    .unwrap();
    assert!(
        filesystem::with_attribute_observer(
            "inspection_opened",
            move || crate::auth::set_object_authorities(
                &path,
                &std::collections::HashMap::from([(profile, crate::auth::L400Authority::Exclude)])
            )
            .map_err(io::Error::other),
            || f.inspect(&name)
        )
        .is_err()
    );
}

#[test]
fn original_scope_owner_and_expected_object_id_cannot_be_rebuilt_from_record() {
    let mut f = Fixture::new();
    let other = Fixture::new();
    f.retain("intent_published");
    let name = f.name();
    let id = filesystem::object_id(&f.path()).unwrap();
    let context = f.session.as_ref().unwrap().context.clone();
    assert!(
        crate::context::with_context(&context, || filesystem::inspect_retained_attributes(
            &f.root,
            &f.path(),
            &id,
            "QGPL",
            &name
        ))
        .is_err()
    );
    assert!(
        other
            .scope(|| filesystem::inspect_retained_attributes(
                &f.root,
                &f.path(),
                &id,
                "QGPL",
                &name
            ))
            .is_err()
    );
    assert!(
        f.scope(|| filesystem::inspect_retained_attributes(
            &f.root,
            &f.path(),
            "record-cannot-mint-this-id",
            "QGPL",
            &name
        ))
        .is_err()
    );
    f.service.take();
    assert!(f.inspect(&name).is_err());
}

#[test]
fn replacement_after_open_is_unstable_and_not_followed_or_repaired() {
    let f = Fixture::new();
    f.retain("intent_published");
    let name = f.name();
    let path = f.pending_path();
    let held = f.outer.path().join("held-record");
    let original = path.clone();
    let result = filesystem::with_attribute_observer(
        "inspection_opened",
        move || {
            fs::rename(&original, &held)?;
            fs::write(&original, b"replacement")
        },
        || f.inspect(&name),
    )
    .unwrap();
    Fixture::status(&result, Location::Pending, Status::Unstable);
    assert_eq!(fs::read(path).unwrap(), b"replacement");
}

#[test]
fn same_inode_change_after_read_invalidates_the_observation() {
    let f = Fixture::new();
    f.retain("intent_published");
    let name = f.name();
    let path = f.pending_path();
    let result = filesystem::with_attribute_observer(
        "inspection_read",
        move || fs::write(&path, b"changed bytes"),
        || f.inspect(&name),
    )
    .unwrap();
    Fixture::status(&result, Location::Pending, Status::Unstable);
}

#[test]
fn growth_after_open_is_bounded_without_truncation_or_repair() {
    let f = Fixture::new();
    f.retain("intent_published");
    let name = f.name();
    let path = f.pending_path();
    let changed = path.clone();
    let result = filesystem::with_attribute_observer(
        "inspection_opened",
        move || {
            std::fs::OpenOptions::new()
                .write(true)
                .open(&changed)?
                .set_len(1_000_001)
        },
        || f.inspect(&name),
    )
    .unwrap();
    Fixture::status(&result, Location::Pending, Status::UnsafeFile);
    assert_eq!(fs::metadata(path).unwrap().len(), 1_000_001);
}

#[test]
fn directory_origin_loss_is_not_recovered_by_restoring_its_path() {
    let f = Fixture::new();
    f.retain("intent_published");
    let name = f.name();
    let pending = f.root.join(".catalog-pending");
    let held = f.root.join(".held-pending");
    let original = pending.clone();
    let retained = held.clone();
    assert!(
        filesystem::with_attribute_observer(
            "inspection_opened",
            move || {
                fs::rename(&original, &retained)?;
                private_directory(&original)
            },
            || f.inspect(&name)
        )
        .is_err()
    );
    fs::remove_dir(&pending).unwrap();
    fs::rename(&held, &pending).unwrap();
    assert!(f.inspect(&name).is_err());
}

#[test]
fn refusing_mutator_consumes_only_safe_typed_summary_and_never_resumes() {
    let f = Fixture::new();
    f.retain("intent_published");
    f.change_record(|record| {
        record["actions"][0]["values"][crate::object::L400_TEXT_ATTR] =
            serde_json::json!(b"PRIVATE_PLAN_VALUE".to_vec())
    });
    let before = f.state();
    let error = f.change().unwrap_err().to_string();
    assert!(error.contains("RetainOnly"));
    assert!(error.contains("NotRecorded"));
    assert!(!error.contains("PRIVATE_PLAN_VALUE"));
    assert_eq!(before, f.state());
}

#[test]
fn disappearing_named_intent_does_not_turn_refusal_into_permission() {
    let f = Fixture::new();
    f.retain("intent_published");
    let path = f.pending_path();
    let held = f.outer.path().join("retained-moved-intent");
    let result = filesystem::with_attribute_observer(
        "inspection_opened",
        move || fs::rename(&path, &held),
        || f.change(),
    );
    assert!(result.is_err());
    assert_eq!(f.text(), b"old");
    assert!(f.files(true).is_empty());
}

fn issuance(result: &Inspection, location: Location, expected: Provenance) {
    Fixture::policy(result);
    assert_eq!(
        result
            .entries
            .iter()
            .find(|e| e.location == location)
            .unwrap()
            .provenance,
        expected,
        "{result:?}"
    );
}

#[test]
fn issuance_live_pending_is_observed_without_delivery_or_effect_permission() {
    let f = Fixture::new();
    f.retain("intent_published");
    let before = f.state();
    let result = f.inspect(&f.name()).unwrap();
    issuance(
        &result,
        Location::Pending,
        Provenance::LiveOriginalPublicationObserved,
    );
    assert_eq!(before, f.state());
    assert_eq!(f.text(), b"old");
    assert!(f.change().is_err());
    assert_eq!(before, f.state());
}

#[test]
fn issuance_audit_and_pending_have_separate_live_publication_witnesses() {
    let f = Fixture::new();
    f.retain("audit_published");
    let result = f.inspect(&f.name()).unwrap();
    for location in [Location::Pending, Location::Audit] {
        issuance(
            &result,
            location,
            Provenance::LiveOriginalPublicationObserved,
        );
    }
    assert_eq!(result.relation, Relation::RecordedPlansAgree);
}

#[test]
fn issuance_failure_after_rename_before_publish_return_is_not_attested() {
    for stage in [
        "intent_before_rename",
        "intent_after_rename",
        "audit_before_rename",
        "audit_after_rename",
    ] {
        let f = Fixture::new();
        f.retain(stage);
        let result = f.inspect(&f.name()).unwrap();
        let location = match stage {
            "intent_before_rename" => Location::PendingTemporary,
            "intent_after_rename" => Location::Pending,
            "audit_before_rename" => Location::AuditTemporary,
            _ => Location::Audit,
        };
        issuance(&result, location, Provenance::NotAttested);
    }
}

#[test]
fn issuance_identical_replacement_record_cannot_inherit_the_witness() {
    let f = Fixture::new();
    f.retain("intent_published");
    let path = f.pending_path();
    let bytes = fs::read(&path).unwrap();
    let replacement = f.outer.path().join("replacement");
    fs::write(&replacement, bytes).unwrap();
    fs::set_permissions(&replacement, fs::Permissions::from_mode(0o600)).unwrap();
    fs::rename(&replacement, path).unwrap();
    let result = f.inspect(&f.name()).unwrap();
    Fixture::sample(&result, Location::Pending, Sample::BeforeObserved);
    issuance(&result, Location::Pending, Provenance::NotAttested);
}

#[test]
fn issuance_same_inode_rewrite_and_restore_does_not_restore_evidence() {
    let f = Fixture::new();
    f.retain("intent_published");
    let path = f.pending_path();
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, b"changed").unwrap();
    fs::write(&path, bytes).unwrap();
    let result = f.inspect(&f.name()).unwrap();
    Fixture::sample(&result, Location::Pending, Sample::BeforeObserved);
    issuance(&result, Location::Pending, Provenance::NotAttested);
}

#[test]
fn issuance_copied_audit_plan_and_actor_labels_do_not_mint_issuance() {
    let f = Fixture::new();
    f.retain("intent_published");
    let path = f.pending_path();
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    value["next"] = 1.into();
    value["writer_observation"] = writer_audit_claim();
    let copy = f
        .root
        .join(".catalog-audit")
        .join(path.file_name().unwrap());
    fs::write(&copy, serde_json::to_vec(&value).unwrap()).unwrap();
    fs::set_permissions(&copy, fs::Permissions::from_mode(0o600)).unwrap();
    let result = f.inspect(&f.name()).unwrap();
    issuance(
        &result,
        Location::Pending,
        Provenance::LiveOriginalPublicationObserved,
    );
    issuance(&result, Location::Audit, Provenance::NotAttested);
    assert_eq!(result.relation, Relation::RecordedPlansAgree);
}

#[test]
fn issuance_changed_logical_objid_is_not_certified_by_physical_identity() {
    let f = Fixture::new();
    f.retain("intent_published");
    xattr::set(
        f.path(),
        crate::object::L400_ID_ATTR,
        b"different-current-id",
    )
    .unwrap();
    let result = f.inspect(&f.name()).unwrap();
    Fixture::sample(&result, Location::Pending, Sample::BeforeObserved);
    issuance(&result, Location::Pending, Provenance::NotAttested);
}

#[test]
fn issuance_cancellation_and_owner_loss_still_block_a_live_witness() {
    let mut f = Fixture::new();
    f.retain("intent_published");
    let name = f.name();
    issuance(
        &f.inspect(&name).unwrap(),
        Location::Pending,
        Provenance::LiveOriginalPublicationObserved,
    );
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(f.inspect(&name).is_err())
    });
    f.service.take();
    assert!(f.inspect(&name).is_err());
}

#[test]
fn issuance_unwind_keeps_real_evidence_but_cannot_clear_poisoned_mutator() {
    let f = Fixture::new();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        f.observed("intent_published", || panic!("synthetic producer unwind"))
    }));
    assert!(result.is_err());
    issuance(
        &f.inspect(&f.name()).unwrap(),
        Location::Pending,
        Provenance::LiveOriginalPublicationObserved,
    );
    assert!(f.change().is_err());
}

#[test]
fn issuance_witness_follows_original_lease_across_a_real_thread() {
    let f = Fixture::new();
    f.retain("intent_published");
    let session = f.session.as_ref().unwrap();
    let lease = session.lifetime.clone();
    let context = session.context.clone();
    let root = f.root.clone();
    let path = f.path();
    let name = f.name();
    let id = filesystem::object_id(&path).unwrap();
    let result = std::thread::spawn(move || {
        crate::storage::with_runtime_lifetime(&lease, || {
            crate::context::with_context(&context, || {
                filesystem::inspect_retained_attributes(&root, &path, &id, "QGPL", &name)
            })
        })
        .unwrap()
        .unwrap()
    })
    .join()
    .unwrap();
    issuance(
        &result,
        Location::Pending,
        Provenance::LiveOriginalPublicationObserved,
    );
}

#[test]
fn issuance_bounded_registry_eviction_degrades_to_not_attested_only() {
    let f = Fixture::new();
    f.change().unwrap();
    let oldest = f.files(true)[0].0.clone();
    for _ in 0..33 {
        f.change().unwrap();
    }
    let result = f.inspect(oldest.file_name().unwrap()).unwrap();
    issuance(&result, Location::Audit, Provenance::NotAttested);
    let mut witnessed = 0;
    for (path, _) in f.files(true) {
        let result = f.inspect(path.file_name().unwrap()).unwrap();
        if result
            .entries
            .iter()
            .any(|e| e.provenance == Provenance::LiveOriginalPublicationObserved)
        {
            witnessed += 1;
        }
    }
    assert_eq!(witnessed, 32);
}

#[test]
fn issuance_late_record_replacement_fails_closed() {
    let f = Fixture::new();
    f.retain("intent_published");
    let path = f.pending_path();
    let name = f.name();
    let result = filesystem::with_attribute_observer(
        "inspection_observed",
        move || {
            let bytes = fs::read(&path)?;
            let copy = path.with_extension("new");
            fs::write(&copy, bytes)?;
            fs::set_permissions(&copy, fs::Permissions::from_mode(0o600))?;
            fs::rename(copy, path)
        },
        || f.inspect(&name),
    )
    .unwrap();
    Fixture::status(&result, Location::Pending, Status::Unstable);
    issuance(&result, Location::Pending, Provenance::NotAttested);
}

#[test]
fn issuance_live_witness_never_bypasses_use_authority_revoked_during_read() {
    let f = Fixture::new();
    f.retain("intent_published");
    let path = f.path();
    let profile = f.session.as_ref().unwrap().context.identity.profile.clone();
    xattr::set(&path, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
    crate::auth::set_object_authorities(
        &path,
        &std::collections::HashMap::from([(profile.clone(), crate::auth::L400Authority::Use)]),
    )
    .unwrap();
    let name = f.name();
    issuance(
        &f.inspect(&name).unwrap(),
        Location::Pending,
        Provenance::LiveOriginalPublicationObserved,
    );
    assert!(
        filesystem::with_attribute_observer(
            "inspection_observed",
            move || {
                crate::auth::set_object_authorities(
                    &path,
                    &std::collections::HashMap::from([(
                        profile,
                        crate::auth::L400Authority::Exclude,
                    )]),
                )
                .map_err(io::Error::other)
            },
            || f.inspect(&name)
        )
        .is_err()
    );
}

#[test]
fn issuance_busy_registry_does_not_block_a_real_publisher_or_mint_later() {
    let f = Fixture::new();
    let lease = f.session.as_ref().unwrap().lifetime.clone();
    let registry = lease
        .original_catalog_publications()
        .unwrap()
        .lock()
        .unwrap();
    f.change().unwrap();
    let name = f.name();
    issuance(
        &f.inspect(&name).unwrap(),
        Location::Audit,
        Provenance::NotAttested,
    );
    drop(registry);
    issuance(
        &f.inspect(&name).unwrap(),
        Location::Audit,
        Provenance::NotAttested,
    );
}

#[test]
fn issuance_poisoned_registry_remains_advisory_and_is_never_reset() {
    let f = Fixture::new();
    let lease = f.session.as_ref().unwrap().lifetime.clone();
    assert!(
        std::thread::spawn(move || {
            let _held = lease
                .original_catalog_publications()
                .unwrap()
                .lock()
                .unwrap();
            panic!("synthetic publication cache unwind");
        })
        .join()
        .is_err()
    );
    f.change().unwrap();
    issuance(
        &f.inspect(&f.name()).unwrap(),
        Location::Audit,
        Provenance::NotAttested,
    );
    assert!(
        f.session
            .as_ref()
            .unwrap()
            .lifetime
            .original_catalog_publications()
            .unwrap()
            .is_poisoned()
    );
}

#[test]
fn issuance_changed_server_context_does_not_inherit_identical_record_labels() {
    let f = Fixture::new();
    f.retain("intent_published");
    let session = f.session.as_ref().unwrap();
    let mut context = session.context.clone();
    context.current_library = "OTHER".into();
    let id = filesystem::object_id(&f.path()).unwrap();
    let result = crate::storage::with_runtime_lifetime(&session.lifetime, || {
        crate::context::with_context(&context, || {
            filesystem::inspect_retained_attributes(&f.root, &f.path(), &id, "QGPL", &f.name())
        })
    })
    .unwrap()
    .unwrap();
    Fixture::sample(&result, Location::Pending, Sample::BeforeObserved);
    issuance(&result, Location::Pending, Provenance::NotAttested);
}

#[test]
fn issuance_registry_does_not_cycle_original_lock_after_real_consumers_drop() {
    let mut f = Fixture::new();
    f.retain("intent_published");
    let lease = f.session.as_ref().unwrap().lifetime.clone();
    f.service.take();
    f.session.take();
    assert!(lock_catalog_root(&f.root).is_err());
    drop(lease);
    drop(lock_catalog_root(&f.root).unwrap());
}

#[test]
fn issuance_replaced_library_does_not_inherit_a_same_target_record() {
    let f = Fixture::new();
    f.retain("intent_published");
    let old = f.root.join("OLDLIB");
    fs::rename(f.root.join("QGPL"), &old).unwrap();
    f.scope(|| crate::object::create_library(&f.root, "QGPL").unwrap());
    fs::rename(old.join("NOTE"), f.path()).unwrap();
    let result = f.inspect(&f.name()).unwrap();
    Fixture::sample(&result, Location::Pending, Sample::BeforeObserved);
    issuance(&result, Location::Pending, Provenance::NotAttested);
}

#[test]
fn issuance_cancellation_at_last_validation_never_leaves_a_witness() {
    let f = Fixture::new();
    let cancel = Arc::new(AtomicBool::new(false));
    let callback_cancel = cancel.clone();
    let result = crate::cancellation::scope(cancel, || {
        f.observed("publication_validated", move || {
            callback_cancel.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        })
    });
    assert!(result.is_err());
    let result = f.inspect(&f.name()).unwrap();
    Fixture::sample(&result, Location::Pending, Sample::BeforeObserved);
    issuance(&result, Location::Pending, Provenance::NotAttested);
}

fn durable_check(result: &Inspection, location: Location, expected: RecordedIdentity) {
    Fixture::policy(result);
    let entry = result
        .entries
        .iter()
        .find(|e| e.location == location)
        .unwrap();
    assert_eq!(entry.recorded_identity, expected, "{result:?}");
    for blocker in [
        DispositionBlocker::EffectiveDispositionDisabled,
        DispositionBlocker::EffectsNotAttested,
        DispositionBlocker::CallerDeliveryNotRecorded,
        DispositionBlocker::ContinuousIntegrityNotProven,
    ] {
        assert!(entry.disposition_blockers.contains(&blocker), "{result:?}");
    }
}

#[test]
fn durable_real_v2_records_descriptor_and_logical_identity_without_permission() {
    let f = Fixture::new();
    f.retain("intent_published");
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(f.pending_path()).unwrap()).unwrap();
    assert_eq!(value["version"], 3);
    assert_eq!(value["origin"]["contract"], 1);
    assert_eq!(value["origin"]["disposition"], "RetainOnly");
    assert_eq!(value["origin"]["delivery"], "NotRecorded");
    assert_eq!(value["origin"]["effects"], "NotAttested");
    assert_eq!(
        value["origin"]["target"]["effective_id"],
        filesystem::object_id(&f.path()).unwrap()
    );
    assert_eq!(
        value["origin"]["target"]["id_observed"]["state"],
        "Attribute"
    );
    let result = f.inspect(&f.name()).unwrap();
    durable_check(
        &result,
        Location::Pending,
        RecordedIdentity::RecordedMatchesCurrentSample,
    );
    issuance(
        &result,
        Location::Pending,
        Provenance::LiveOriginalPublicationObserved,
    );
    assert!(f.change().is_err());
}

#[test]
fn durable_historical_v1_is_read_without_synthesizing_origin_or_provenance() {
    let f = Fixture::new();
    f.retain("intent_published");
    f.change_record(|r| {
        r["version"] = 1.into();
        r.as_object_mut().unwrap().remove("origin");
        r.as_object_mut().unwrap().remove("writer_observation");
    });
    let before = f.state();
    let result = f.inspect(&f.name()).unwrap();
    Fixture::sample(&result, Location::Pending, Sample::BeforeObserved);
    durable_check(&result, Location::Pending, RecordedIdentity::NotRecorded);
    issuance(&result, Location::Pending, Provenance::NotAttested);
    assert_eq!(before, f.state());
}

#[test]
fn durable_v1_with_origin_and_origin_null_are_never_promoted() {
    for variant in 0..3 {
        let f = Fixture::new();
        f.retain("intent_published");
        f.change_record(|r| match variant {
            0 => r["version"] = 1.into(),
            1 => {
                r["version"] = 1.into();
                r["origin"] = serde_json::Value::Null;
            }
            _ => r["origin"] = serde_json::Value::Null,
        });
        let result = f.inspect(&f.name()).unwrap();
        let entry = &result.entries[0];
        assert!(!matches!(entry.status, Status::Observed { .. }));
        durable_check(&result, Location::Pending, RecordedIdentity::NotRecorded);
        issuance(&result, Location::Pending, Provenance::NotAttested);
    }
}

#[test]
fn durable_missing_unknown_future_and_incomplete_contracts_are_rejected() {
    for variant in 0..7 {
        let f = Fixture::new();
        f.retain("intent_published");
        f.change_record(|r| match variant {
            0 => {
                r.as_object_mut().unwrap().remove("origin");
            }
            1 => r["version"] = 4.into(),
            2 => r["origin"]["contract"] = 2.into(),
            3 => {
                r["origin"].as_object_mut().unwrap().remove("runtime");
            }
            4 => r["origin"]["unexpected"] = true.into(),
            5 => {
                r["origin"]["target"]
                    .as_object_mut()
                    .unwrap()
                    .remove("id_observed");
            }
            _ => r["origin"]["disposition"] = "Ready".into(),
        });
        let result = f.inspect(&f.name()).unwrap();
        assert!(!matches!(result.entries[0].status, Status::Observed { .. }));
        durable_check(&result, Location::Pending, RecordedIdentity::NotRecorded);
    }
}

#[test]
fn durable_duplicate_origin_fields_and_nested_identity_keys_are_rejected() {
    for nested in [false, true] {
        let f = Fixture::new();
        f.retain("intent_published");
        let path = f.pending_path();
        let mut text = fs::read_to_string(&path).unwrap();
        if nested {
            let index = text.find("\"origin\":{").unwrap() + "\"origin\":{ ".len() - 1;
            text.insert_str(index, "\"contract\":1,");
        } else {
            text.insert_str(1, "\"origin\":null,");
        }
        fs::write(path, text).unwrap();
        Fixture::status(
            &f.inspect(&f.name()).unwrap(),
            Location::Pending,
            Status::Malformed,
        );
    }
}

#[test]
fn durable_origin_action_and_existing_id_contradictions_are_rejected() {
    for variant in 0..4 {
        let f = Fixture::new();
        f.retain("intent_published");
        f.change_record(|r| match variant {
            0 => r["origin"]["target"]["physical"]["inode"] = 7.into(),
            1 => r["origin"]["target"]["effective_id"] = "wrong".into(),
            2 => r["origin"]["target"]["id_observed"] = serde_json::json!({"state":"Missing"}),
            _ => r["origin"]["library_name"] = "OTHER".into(),
        });
        Fixture::status(
            &f.inspect(&f.name()).unwrap(),
            Location::Pending,
            Status::UnsupportedProducer,
        );
    }
}

#[test]
fn durable_missing_id_is_explicit_and_not_called_a_preexisting_attribute() {
    let f = Fixture::new();
    xattr::remove(f.path(), crate::object::L400_ID_ATTR).unwrap();
    let fallback = filesystem::object_id(&f.path()).unwrap();
    assert!(fallback.starts_with("FS:"));
    f.retain("intent_published");
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(f.pending_path()).unwrap()).unwrap();
    assert_eq!(
        value["origin"]["target"]["id_observed"],
        serde_json::json!({"state":"Missing"})
    );
    assert_eq!(value["origin"]["target"]["effective_id"], fallback);
    assert!(value["actions"][0]["before"][crate::object::L400_ID_ATTR].is_null());
    assert!(
        xattr::get(f.path(), crate::object::L400_ID_ATTR)
            .unwrap()
            .is_none()
    );
    durable_check(
        &f.inspect(&f.name()).unwrap(),
        Location::Pending,
        RecordedIdentity::RecordedMatchesCurrentSample,
    );
}

#[test]
fn durable_missing_id_observation_stays_usable_after_the_real_plan_inserts_id() {
    let f = Fixture::new();
    xattr::remove(f.path(), crate::object::L400_ID_ATTR).unwrap();
    f.retain("audit_published");
    assert!(
        xattr::get(f.path(), crate::object::L400_ID_ATTR)
            .unwrap()
            .is_some()
    );
    let result = f.inspect(&f.name()).unwrap();
    durable_check(
        &result,
        Location::Audit,
        RecordedIdentity::RecordedMatchesCurrentSample,
    );
    issuance(
        &result,
        Location::Audit,
        Provenance::LiveOriginalPublicationObserved,
    );
}

#[test]
fn durable_forged_matching_record_has_samples_but_no_issuer_capability() {
    let f = Fixture::new();
    f.retain("intent_published");
    let path = f.pending_path();
    let bytes = fs::read(&path).unwrap();
    let copy = f.outer.path().join("copy");
    fs::write(&copy, bytes).unwrap();
    fs::set_permissions(&copy, fs::Permissions::from_mode(0o600)).unwrap();
    fs::rename(copy, path).unwrap();
    let result = f.inspect(&f.name()).unwrap();
    durable_check(
        &result,
        Location::Pending,
        RecordedIdentity::RecordedMatchesCurrentSample,
    );
    issuance(&result, Location::Pending, Provenance::NotAttested);
    assert!(
        result.entries[0]
            .disposition_blockers
            .contains(&DispositionBlocker::OriginalPublicationNotAttested)
    );
}

#[test]
fn durable_runtime_or_library_record_mismatch_is_observed_not_adopted() {
    for library in [false, true] {
        let f = Fixture::new();
        f.retain("intent_published");
        f.change_record(|r| {
            if library {
                r["origin"]["library"]["physical"]["inode"] = 7.into();
            } else {
                r["origin"]["runtime"][0]["inode"] = 7.into();
            }
        });
        let result = f.inspect(&f.name()).unwrap();
        durable_check(
            &result,
            Location::Pending,
            RecordedIdentity::RecordedMismatch,
        );
        assert!(
            result.entries[0]
                .disposition_blockers
                .contains(&DispositionBlocker::RecordedIdentityMismatch)
        );
    }
}

#[test]
fn durable_companion_origin_disagreement_cannot_be_hidden_by_matching_values() {
    let f = Fixture::new();
    f.retain("audit_published");
    let (path, bytes) = f.files(true).pop().unwrap();
    let mut record: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    record["origin"]["runtime"][0]["inode"] = 7.into();
    fs::write(path, serde_json::to_vec(&record).unwrap()).unwrap();
    let result = f.inspect(&f.name()).unwrap();
    assert_eq!(result.relation, Relation::ConflictingRecordedPlans);
    durable_check(&result, Location::Audit, RecordedIdentity::RecordedMismatch);
}

#[test]
fn durable_library_id_revocation_after_partial_effect_is_retained_and_not_replayed() {
    let f = Fixture::new();
    let library = f.root.join("QGPL");
    let result = f.observed("written", move || {
        xattr::set(library, crate::object::L400_ID_ATTR, b"changed-library-id")
    });
    assert!(result.is_err());
    assert!(!f.files(false).is_empty());
    assert!(f.files(true).is_empty());
    durable_check(
        &f.inspect(&f.name()).unwrap(),
        Location::Pending,
        RecordedIdentity::RecordedMismatch,
    );
}

#[test]
fn durable_v2_is_not_deserializable_by_the_legacy_replay_reader() {
    let f = Fixture::new();
    f.retain("intent_published");
    let before = f.state();
    assert!(filesystem::recover(&f.root).is_err());
    assert_eq!(before, f.state());
    durable_check(
        &f.inspect(&f.name()).unwrap(),
        Location::Pending,
        RecordedIdentity::RecordedMatchesCurrentSample,
    );
}

fn durable_history_fixture() -> Fixture {
    let f = Fixture::new();
    // Real product bootstrap installs the compiled DSPAUD definition used by
    // its authority gate. No test substitute for the command catalog.
    f.scope(|| crate::bootstrap_l400_root(&f.root)).unwrap();
    f
}

fn durable_history(f: &Fixture) -> io::Result<Response> {
    f.scope(|| {
        filesystem::audit_view::command(
            f.session.as_ref().unwrap(),
            &Request {
                version: PROTOCOL_VERSION,
                command: "DSPAUD".into(),
                arguments: crate::cl::tokenize("SCOPE(*CATALOG)").unwrap(),
                structured: true,
            },
        )
    })
}

#[test]
fn durable_actual_history_consumer_reads_mixed_versions_without_claiming_delivery() {
    let f = durable_history_fixture();
    f.change().unwrap();
    let (path, bytes) = f.files(true).pop().unwrap();
    let mut legacy: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    legacy["version"] = 1.into();
    legacy.as_object_mut().unwrap().remove("origin");
    legacy.as_object_mut().unwrap().remove("writer_observation");
    legacy["id"] = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into();
    let legacy_path = path
        .parent()
        .unwrap()
        .join("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.json");
    fs::write(&legacy_path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    fs::set_permissions(&legacy_path, fs::Permissions::from_mode(0o600)).unwrap();
    let before = f.state();
    let response = durable_history(&f).unwrap();
    assert_eq!(response.code, "CPF0000");
    assert_eq!(response.tables[0].rows.len(), 2);
    assert!(response.message.contains("Recorded catalog changes"));
    assert!(!response.message.contains("effective_id"));
    assert_eq!(before, f.state());
}

#[test]
fn durable_actual_history_consumer_rejects_bad_v2_without_partial_projection() {
    let f = durable_history_fixture();
    f.change().unwrap();
    assert_eq!(durable_history(&f).unwrap().tables[0].rows.len(), 1);
    let (path, bytes) = f.files(true).pop().unwrap();
    let mut record: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    record["origin"]["effects"] = "Verified".into();
    fs::write(path, serde_json::to_vec(&record).unwrap()).unwrap();
    let before = f.state();
    assert!(durable_history(&f).is_err());
    assert_eq!(before, f.state());
}

#[test]
fn durable_regression_attribute_id_cannot_disappear_into_an_equal_fallback() {
    let f = Fixture::new();
    let meta = fs::metadata(f.path()).unwrap();
    let fallback = format!("FS:{}:{}", meta.dev(), meta.ino());
    xattr::set(f.path(), crate::object::L400_ID_ATTR, fallback.as_bytes()).unwrap();
    f.retain("intent_published");
    xattr::remove(f.path(), crate::object::L400_ID_ATTR).unwrap();
    assert_eq!(filesystem::object_id(&f.path()).unwrap(), fallback);
    durable_check(
        &f.inspect(&f.name()).unwrap(),
        Location::Pending,
        RecordedIdentity::RecordedMismatch,
    );
}

#[test]
fn durable_regression_extra_path_prefix_cannot_be_truncated_into_another_target() {
    let f = durable_history_fixture();
    f.change().unwrap();
    assert_eq!(durable_history(&f).unwrap().tables[0].rows.len(), 1);
    let (path, bytes) = f.files(true).pop().unwrap();
    let mut r: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    r["actions"][0]["path"] = "EXTRA/QGPL/NOTE".into();
    fs::write(path, serde_json::to_vec(&r).unwrap()).unwrap();
    assert!(durable_history(&f).is_err());
}

#[test]
fn durable_regression_inconsistent_id_snapshot_is_rejected_before_journal_publication() {
    let f = Fixture::new();
    xattr::remove(f.path(), crate::object::L400_ID_ATTR).unwrap();
    let id = filesystem::object_id(&f.path()).unwrap();
    let path = f.path();
    let called = Arc::new(AtomicBool::new(false));
    let callback_called = called.clone();
    let result = f.observed("before_origin_capture", move || {
        callback_called.store(true, std::sync::atomic::Ordering::SeqCst);
        xattr::set(path, crate::object::L400_ID_ATTR, id.as_bytes())
    });
    assert!(called.load(std::sync::atomic::Ordering::SeqCst));
    assert!(result.is_err());
    assert!(f.files(false).is_empty());
    assert!(f.files(true).is_empty());
    assert_eq!(f.text(), b"old");
}

#[test]
fn durable_private_qtemp_plan_preserves_its_exact_session_namespace() {
    let f = Fixture::new();
    let session = f.session.as_ref().unwrap();
    let path = session.context.qtemp.join("NOTE");
    f.scope(|| {
        fs::write(&path, b"private payload").unwrap();
        crate::object::catalog_object(&path, "*PGM", Some("NATIVE"), Some("old")).unwrap();
        xattr::set(&path, crate::object::L400_CHANGED_ATTR, b"1").unwrap();
    });
    let id = filesystem::object_id(&path).unwrap();
    assert!(
        filesystem::with_attribute_observer(
            "intent_published",
            || Err(io::Error::other("synthetic retained private plan")),
            || {
                f.scope(|| filesystem::change_text_as_original(&f.root, &path, &id, "QTEMP", "new"))
            }
        )
        .is_err()
    );
    let result = f
        .scope(|| filesystem::inspect_retained_attributes(&f.root, &path, &id, "QTEMP", &f.name()))
        .unwrap();
    durable_check(
        &result,
        Location::Pending,
        RecordedIdentity::RecordedMatchesCurrentSample,
    );
    issuance(
        &result,
        Location::Pending,
        Provenance::LiveOriginalPublicationObserved,
    );
    assert_eq!(fs::read(path).unwrap(), b"private payload");
}

use filesystem::{EffectObservation, WriterValidationObservation};
fn writer_audit_claim() -> serde_json::Value {
    serde_json::json!({"contract":1,"validation":"ChecksObservedBeforeAuditPublication",
        "effects":"PlannedValuesReadBackAfterSync","delivery":"NotRecorded"})
}
fn writer_fields(result: &Inspection, location: Location, observed: bool) {
    Fixture::policy(result);
    let entry = result
        .entries
        .iter()
        .find(|e| e.location == location)
        .unwrap();
    assert_eq!(
        entry.writer_validation,
        if observed {
            WriterValidationObservation::RecordedChecksBeforeAuditPublication
        } else {
            WriterValidationObservation::NotRecorded
        }
    );
    assert_eq!(
        entry.writer_effects,
        if observed {
            EffectObservation::RecordedPlannedValuesReadBackAfterSync
        } else {
            EffectObservation::NotRecorded
        }
    );
    for blocker in [
        DispositionBlocker::EffectiveDispositionDisabled,
        DispositionBlocker::EffectsNotAttested,
        DispositionBlocker::CallerDeliveryNotRecorded,
        DispositionBlocker::ContinuousIntegrityNotProven,
    ] {
        assert!(entry.disposition_blockers.contains(&blocker));
    }
}

#[test]
fn writer_initial_intent_has_no_validation_or_effect_declaration() {
    let f = Fixture::new();
    f.retain("intent_published");
    let r: serde_json::Value =
        serde_json::from_slice(&fs::read(f.pending_path()).unwrap()).unwrap();
    assert_eq!(r["version"], 3);
    assert_eq!(r["writer_observation"]["validation"], "NotRecorded");
    assert_eq!(r["writer_observation"]["effects"], "NotRecorded");
    writer_fields(&f.inspect(&f.name()).unwrap(), Location::Pending, false);
}
#[test]
fn writer_audit_declares_only_real_checks_and_readback_before_publication() {
    let f = Fixture::new();
    f.retain("audit_published");
    let before = f.state();
    let result = f.inspect(&f.name()).unwrap();
    writer_fields(&result, Location::Pending, false);
    writer_fields(&result, Location::Audit, true);
    assert_eq!(result.relation, Relation::RecordedPlansAgree);
    issuance(
        &result,
        Location::Audit,
        Provenance::LiveOriginalPublicationObserved,
    );
    assert_eq!(before, f.state());
}
#[test]
fn writer_audit_without_pending_still_does_not_prove_caller_delivery() {
    let f = Fixture::new();
    f.change().unwrap();
    assert!(f.files(false).is_empty());
    writer_fields(&f.inspect(&f.name()).unwrap(), Location::Audit, true);
}
#[test]
fn writer_failures_after_sync_and_during_readback_create_no_audit_claim() {
    for stage in ["effect_synced", "effect_value_read", "writer_observed"] {
        let f = Fixture::new();
        f.retain(stage);
        assert!(f.files(true).is_empty());
        writer_fields(&f.inspect(&f.name()).unwrap(), Location::Pending, false);
    }
}
#[test]
fn writer_changed_value_after_sync_is_not_read_back_as_planned() {
    let f = Fixture::new();
    let path = f.path();
    assert!(
        f.observed("effect_synced", move || xattr::set(
            path,
            crate::object::L400_TEXT_ATTR,
            b"outside value"
        ))
        .is_err()
    );
    assert!(f.files(true).is_empty());
    writer_fields(&f.inspect(&f.name()).unwrap(), Location::Pending, false);
}
#[test]
fn writer_cancellation_at_validation_boundary_does_not_publish_a_receipt() {
    let f = Fixture::new();
    let cancel = Arc::new(AtomicBool::new(false));
    let c = cancel.clone();
    assert!(
        crate::cancellation::scope(cancel, || f.observed("writer_observed", move || {
            c.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }))
        .is_err()
    );
    assert!(f.files(true).is_empty());
    writer_fields(&f.inspect(&f.name()).unwrap(), Location::Pending, false);
}
#[test]
fn writer_intent_substitution_after_validation_blocks_the_real_token() {
    let f = Fixture::new();
    let pending = f.root.join(".catalog-pending");
    assert!(
        f.observed("writer_observed", move || {
            let path = fs::read_dir(&pending)?.next().unwrap()?.path();
            let bytes = fs::read(&path)?;
            let replacement = pending.join("other");
            fs::write(&replacement, bytes)?;
            fs::set_permissions(&replacement, fs::Permissions::from_mode(0o600))?;
            fs::rename(replacement, path)
        })
        .is_err()
    );
    assert!(f.files(true).is_empty());
    writer_fields(&f.inspect(&f.name()).unwrap(), Location::Pending, false);
}
#[test]
fn writer_uncommitted_audit_temporary_is_a_declaration_without_live_issuance() {
    let f = Fixture::new();
    f.retain("audit_before_rename");
    let result = f.inspect(&f.name()).unwrap();
    writer_fields(&result, Location::AuditTemporary, true);
    issuance(&result, Location::AuditTemporary, Provenance::NotAttested);
}
#[test]
fn writer_forged_recorded_declaration_cannot_mint_original_provenance() {
    let f = Fixture::new();
    f.retain("intent_published");
    let mut value: serde_json::Value =
        serde_json::from_slice(&fs::read(f.pending_path()).unwrap()).unwrap();
    value["next"] = 1.into();
    value["writer_observation"] = writer_audit_claim();
    let path = f.root.join(".catalog-audit").join(f.name());
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let result = f.inspect(&f.name()).unwrap();
    writer_fields(&result, Location::Audit, true);
    issuance(&result, Location::Audit, Provenance::NotAttested);
}
#[test]
fn writer_historical_v2_audit_does_not_gain_checks_from_its_phase_or_samples() {
    let f = Fixture::new();
    f.change().unwrap();
    let (path, bytes) = f.files(true).pop().unwrap();
    let mut r: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    r["version"] = 2.into();
    r.as_object_mut().unwrap().remove("writer_observation");
    fs::write(path, serde_json::to_vec(&r).unwrap()).unwrap();
    let result = f.inspect(&f.name()).unwrap();
    Fixture::sample(&result, Location::Audit, Sample::PlannedObserved);
    writer_fields(&result, Location::Audit, false);
    issuance(&result, Location::Audit, Provenance::NotAttested);
}
#[test]
fn writer_missing_null_future_unknown_and_duplicate_declarations_are_rejected() {
    for variant in 0..6 {
        let f = Fixture::new();
        f.retain("intent_published");
        if variant == 5 {
            let path = f.pending_path();
            let mut text = fs::read_to_string(&path).unwrap();
            text.insert_str(1, "\"writer_observation\":null,");
            fs::write(path, text).unwrap();
        } else {
            f.change_record(|r| match variant {
                0 => {
                    r.as_object_mut().unwrap().remove("writer_observation");
                }
                1 => r["writer_observation"] = serde_json::Value::Null,
                2 => r["writer_observation"]["contract"] = 2.into(),
                3 => r["writer_observation"]["delivery"] = "Delivered".into(),
                _ => r["writer_observation"]["unexpected"] = true.into(),
            });
        }
        let result = f.inspect(&f.name()).unwrap();
        assert!(!matches!(result.entries[0].status, Status::Observed { .. }));
        writer_fields(&result, Location::Pending, false);
    }
}
#[test]
fn writer_partial_or_wrong_phase_claims_and_old_version_injection_are_rejected() {
    for variant in 0..4 {
        let f = Fixture::new();
        f.retain("intent_published");
        f.change_record(|r| match variant {
            0 => r["writer_observation"] = writer_audit_claim(),
            1 => {
                r["writer_observation"]["validation"] =
                    "ChecksObservedBeforeAuditPublication".into()
            }
            2 => r["writer_observation"]["effects"] = "PlannedValuesReadBackAfterSync".into(),
            _ => r["version"] = 2.into(),
        });
        Fixture::status(
            &f.inspect(&f.name()).unwrap(),
            Location::Pending,
            Status::UnsupportedProducer,
        );
    }
}
#[test]
fn writer_late_record_replacement_removes_declarations_from_the_result() {
    let f = Fixture::new();
    f.change().unwrap();
    let path = f.files(true).pop().unwrap().0;
    let result = filesystem::with_attribute_observer(
        "inspection_observed",
        move || {
            let copy = path.with_extension("replacement");
            let bytes = fs::read(&path)?;
            fs::write(&copy, bytes)?;
            fs::set_permissions(&copy, fs::Permissions::from_mode(0o600))?;
            fs::rename(copy, path)
        },
        || f.inspect(&f.name()),
    )
    .unwrap();
    writer_fields(&result, Location::Audit, false);
}
#[test]
fn writer_real_history_consumer_accepts_v1_v2_v3_and_rejects_forged_stronger_claims() {
    let f = durable_history_fixture();
    f.change().unwrap();
    let (original_path, bytes) = f.files(true).pop().unwrap();
    for (id, version) in [
        ("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", 2),
        ("cccccccccccccccccccccccccccccccc", 1),
    ] {
        let mut r: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        r["id"] = id.into();
        r["version"] = version.into();
        r.as_object_mut().unwrap().remove("writer_observation");
        if version == 1 {
            r.as_object_mut().unwrap().remove("origin");
        }
        let path = f.root.join(".catalog-audit").join(format!("{id}.json"));
        fs::write(&path, serde_json::to_vec(&r).unwrap()).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }
    assert_eq!(durable_history(&f).unwrap().tables[0].rows.len(), 3);
    let path = original_path;
    let mut r: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    r["writer_observation"]["effects"] = "AllEffectsVerified".into();
    fs::write(path, serde_json::to_vec(&r).unwrap()).unwrap();
    assert!(durable_history(&f).is_err());
}

#[test]
fn writer_authority_revocation_after_samples_prevents_audit_declaration() {
    let f = Fixture::new();
    let path = f.path();
    let profile = f.session.as_ref().unwrap().context.identity.profile.clone();
    let callback_profile = profile.clone();
    let callback_path = path.clone();
    assert!(
        f.observed("writer_observed", move || {
            xattr::set(&callback_path, crate::object::L400_OWNER_ATTR, b"OTHER")?;
            crate::auth::set_object_authorities(
                &callback_path,
                &std::collections::HashMap::from([(
                    callback_profile,
                    crate::auth::L400Authority::Exclude,
                )]),
            )
            .map_err(io::Error::other)
        })
        .is_err()
    );
    assert!(f.files(true).is_empty());
    crate::auth::set_object_authorities(
        &path,
        &std::collections::HashMap::from([(profile, crate::auth::L400Authority::Use)]),
    )
    .unwrap();
    writer_fields(&f.inspect(&f.name()).unwrap(), Location::Pending, false);
}

#[test]
fn writer_owner_loss_after_samples_is_not_returned_as_success() {
    let mut f = Fixture::new();
    let service = f.service.take().unwrap();
    assert!(
        f.observed("writer_observed", move || {
            drop(service);
            Ok(())
        })
        .is_err()
    );
    assert!(f.files(true).is_empty());
    assert!(!f.files(false).is_empty());
    assert!(f.inspect(&f.name()).is_err());
}
