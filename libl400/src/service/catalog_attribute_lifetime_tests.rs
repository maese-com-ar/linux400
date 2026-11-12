//! Actual CHGOBJD producer, original Service and new own journals only.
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
    fn record(&self, audit: bool) -> serde_json::Value {
        let files = self.files(audit);
        let (_, bytes) = files
            .iter()
            .find(|(p, _)| p.extension().is_some_and(|e| e == "json"))
            .unwrap();
        let record: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        println!("OWNED_ATTRIBUTE_WITNESS {}", record);
        record
    }
    fn text(&self) -> Vec<u8> {
        xattr::get(self.path(), crate::object::L400_TEXT_ATTR)
            .unwrap()
            .unwrap()
    }
    fn no_effect(&self) {
        assert_eq!(self.text(), b"old");
        assert!(self.files(false).is_empty());
        assert!(self.files(true).is_empty());
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.session.take();
        self.service.take();
        crate::storage::close_sled_under(&self.root).unwrap();
    }
}

#[test]
fn real_session_chgobjd_commits_text_with_original_actor_and_v1_audit() {
    let mut f = Fixture::new();
    let id = filesystem::object_id(&f.path()).unwrap();
    let request = Request {
        version: PROTOCOL_VERSION,
        command: "CHGOBJD".into(),
        arguments: crate::cl::tokenize(&format!(
            "OBJ(QGPL/NOTE) OBJTYPE(*PGM) OBJID({id}) TEXT('new')"
        ))
        .unwrap(),
        structured: true,
    };
    let response = f.session.as_mut().unwrap().execute(request);
    assert_eq!(response.code, "CPF0000", "{response:?}");
    assert_eq!(f.text(), b"new");
    assert!(f.files(false).is_empty());
    let audit = f.record(true);
    assert_eq!(audit["version"], 3);
    assert_eq!(audit["next"], 1);
    assert_eq!(audit["command"], "CHGOBJD");
    assert_eq!(
        audit["profile"],
        f.session.as_ref().unwrap().context.identity.profile
    );
    assert_eq!(
        audit["actions"][0]["before"][crate::object::L400_TEXT_ATTR],
        serde_json::json!(b"old".to_vec())
    );
    assert_eq!(fs::read(f.path()).unwrap(), b"original payload");
}

#[test]
fn library_object_uses_qsys_authority_library_instead_of_physical_parent() {
    let mut f = Fixture::new();
    let id = filesystem::object_id(&f.root.join("QGPL")).unwrap();
    let request = Request {
        version: PROTOCOL_VERSION,
        command: "CHGOBJD".into(),
        arguments: crate::cl::tokenize(&format!(
            "OBJ(QSYS/QGPL) OBJTYPE(*LIB) OBJID({id}) TEXT('library text')"
        ))
        .unwrap(),
        structured: true,
    };
    let response = f.session.as_mut().unwrap().execute(request);
    assert_eq!(response.code, "CPF0000", "{response:?}");
    assert_eq!(
        xattr::get(f.root.join("QGPL"), crate::object::L400_TEXT_ATTR)
            .unwrap()
            .unwrap(),
        b"library text"
    );
}

#[test]
fn context_without_original_lease_does_not_authorize_journal_or_metadata() {
    let f = Fixture::new();
    let context = f.session.as_ref().unwrap().context.clone();
    let id = filesystem::object_id(&f.path()).unwrap();
    assert!(
        crate::context::with_context(&context, || filesystem::change_text_as_original(
            &f.root,
            &f.path(),
            &id,
            "QGPL",
            "new"
        ))
        .is_err()
    );
    f.no_effect();
}

#[test]
fn foreign_original_and_wrong_object_id_have_no_effect() {
    let f = Fixture::new();
    let other = Fixture::new();
    let id = filesystem::object_id(&f.path()).unwrap();
    assert!(
        other
            .scope(|| filesystem::change_text_as_original(&f.root, &f.path(), &id, "QGPL", "new"))
            .is_err()
    );
    assert!(
        f.scope(|| filesystem::change_text_as_original(
            &f.root,
            &f.path(),
            "foreign-id",
            "QGPL",
            "new"
        ))
        .is_err()
    );
    f.no_effect();
}

#[test]
fn expired_owner_refuses_before_journal_creation() {
    let mut f = Fixture::new();
    f.service.take();
    assert!(f.change().is_err());
    f.no_effect();
}

#[test]
fn owner_closed_after_preparation_has_no_journal_or_attribute_effect() {
    let mut f = Fixture::new();
    let owner = f.service.take().unwrap();
    assert!(
        f.observed("prepared", move || {
            drop(owner);
            Ok(())
        })
        .is_err()
    );
    f.no_effect();
}

#[test]
fn owner_closed_after_intent_retains_original_before_and_plan_without_replay() {
    let mut f = Fixture::new();
    let owner = f.service.take().unwrap();
    assert!(
        f.observed("intent_published", move || {
            drop(owner);
            Ok(())
        })
        .is_err()
    );
    assert_eq!(f.text(), b"old");
    let record = f.record(false);
    assert_eq!(record["next"], 0);
    assert!(f.files(true).is_empty());
    assert_eq!(
        record["actions"][0]["values"][crate::object::L400_TEXT_ATTR],
        serde_json::json!(b"new".to_vec())
    );
}

#[test]
fn revocation_after_real_text_write_returns_error_with_partial_intent() {
    let mut f = Fixture::new();
    let owner = f.service.take().unwrap();
    assert!(
        f.observed("text_written", move || {
            drop(owner);
            Ok(())
        })
        .is_err()
    );
    assert_eq!(f.text(), b"new");
    assert_eq!(f.record(false)["next"], 0);
    assert!(f.files(true).is_empty());
}

#[test]
fn cancelled_before_admission_has_no_effect_and_does_not_revoke_owner() {
    let f = Fixture::new();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(f.change().is_err())
    });
    f.no_effect();
    f.change().unwrap();
    assert_eq!(f.text(), b"new");
}

#[test]
fn cancellation_after_intent_keeps_record_and_live_owner() {
    let f = Fixture::new();
    let flag = Arc::new(AtomicBool::new(false));
    let cancel = flag.clone();
    crate::cancellation::scope(flag, || {
        assert!(
            f.observed("intent_published", move || {
                cancel.store(true, std::sync::atomic::Ordering::Release);
                Ok(())
            })
            .is_err()
        )
    });
    f.session.as_ref().unwrap().lifetime.check().unwrap();
    assert_eq!(f.text(), b"old");
    assert_eq!(f.record(false)["next"], 0);
    let before = f.files(false);
    assert!(f.change().is_err());
    assert_eq!(before, f.files(false));
}

#[test]
fn unwind_after_intent_keeps_evidence_and_blocks_another_attempt() {
    let f = Fixture::new();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        f.observed("intent_published", || panic!("after actual intent"))
    }));
    assert!(result.is_err());
    let before = f.files(false);
    assert!(!before.is_empty());
    assert!(f.change().is_err());
    assert_eq!(f.files(false), before);
    assert_eq!(f.text(), b"old");
}

#[test]
fn opaque_pending_record_is_not_ignored_repaired_or_replaced() {
    let f = Fixture::new();
    let path = f.root.join(".catalog-pending/unknown.bin");
    fs::write(&path, b"original opaque evidence").unwrap();
    let before = f.files(false);
    assert!(f.change().is_err());
    assert_eq!(before, f.files(false));
    assert_eq!(f.text(), b"old");
}

#[test]
fn partial_root_startup_refuses_without_replaying_or_changing_record() {
    let mut f = Fixture::new();
    assert!(
        f.observed("text_written", || Err(io::Error::other(
            "synthetic lost acknowledgement"
        )))
        .is_err()
    );
    let before = f.files(false);
    f.session.take();
    f.service.take();
    let error = Service::bind(&f.root, &f.outer.path().join("next-socket"))
        .err()
        .unwrap();
    assert!(error.to_string().contains("automatic replay"));
    assert_eq!(before, f.files(false));
    assert_eq!(f.text(), b"new");
}

#[test]
fn pending_directory_replacement_revokes_original_even_after_restoration() {
    let f = Fixture::new();
    let root = f.root.clone();
    let pending = root.join(".catalog-pending");
    let held = root.join(".held-pending");
    let original = pending.clone();
    let retained = held.clone();
    assert!(
        f.observed("intent_published", move || {
            fs::rename(&original, &retained)?;
            private_directory(&original)
        })
        .is_err()
    );
    assert_eq!(f.text(), b"old");
    assert!(fs::read_dir(&held).unwrap().next().is_some());
    assert!(f.files(false).is_empty());
    fs::remove_dir(&pending).unwrap();
    fs::rename(&held, &pending).unwrap();
    assert!(f.change().is_err());
}

#[test]
fn audit_directory_replacement_retains_intent_and_does_not_redirect_audit() {
    let f = Fixture::new();
    let audit = f.root.join(".catalog-audit");
    let held = f.root.join(".held-audit");
    let original = audit.clone();
    let retained = held.clone();
    assert!(
        f.observed("effect_synced", move || {
            fs::rename(&original, &retained)?;
            private_directory(&original)
        })
        .is_err()
    );
    assert_eq!(f.text(), b"new");
    assert!(f.files(true).is_empty());
    assert_eq!(f.record(false)["next"], 0);
    fs::remove_dir(&audit).unwrap();
    fs::rename(&held, &audit).unwrap();
}

#[test]
fn failure_before_intent_rename_preserves_complete_temporary_and_no_text_change() {
    let f = Fixture::new();
    assert!(
        f.observed("intent_before_rename", || Err(io::Error::other(
            "synthetic pre-rename fault"
        )))
        .is_err()
    );
    let pending = f.files(false);
    assert_eq!(pending.len(), 1);
    assert!(pending[0].0.extension().is_some_and(|e| e == "tmp"));
    assert_eq!(f.text(), b"old");
    assert!(f.change().is_err());
}

#[test]
fn audit_after_rename_error_preserves_both_records_without_acknowledging_success() {
    let f = Fixture::new();
    assert!(
        f.observed("audit_after_rename", || Err(io::Error::other(
            "synthetic lost audit sync"
        )))
        .is_err()
    );
    assert_eq!(f.text(), b"new");
    assert_eq!(f.record(false)["next"], 0);
    assert_eq!(f.record(true)["next"], 1);
    assert!(f.change().is_err());
}

#[test]
fn preexisting_audit_identity_is_never_overwritten() {
    let f = Fixture::new();
    let root = f.root.clone();
    assert!(
        f.observed("effect_synced", move || {
            let pending = fs::read_dir(root.join(".catalog-pending"))?
                .next()
                .unwrap()?
                .file_name();
            fs::write(
                root.join(".catalog-audit").join(pending),
                b"preexisting evidence",
            )
        })
        .is_err()
    );
    assert_eq!(f.record(false)["next"], 0);
    assert!(
        f.files(true)
            .iter()
            .any(|(_, bytes)| bytes == b"preexisting evidence")
    );
    assert_eq!(f.files(true).len(), 2);
}

#[test]
fn error_after_own_intent_removal_has_audit_but_does_not_prove_delivery() {
    let f = Fixture::new();
    assert!(
        f.observed("intent_removed", || Err(io::Error::other(
            "synthetic caller interruption"
        )))
        .is_err()
    );
    assert!(f.files(false).is_empty());
    assert_eq!(f.record(true)["next"], 1);
    assert_eq!(f.text(), b"new");
}

#[test]
fn live_authority_all_is_required_and_original_lease_does_not_grant_it() {
    let f = Fixture::new();
    let profile = f.session.as_ref().unwrap().context.identity.profile.clone();
    xattr::set(f.path(), crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
    crate::auth::set_object_authorities(
        &f.path(),
        &std::collections::HashMap::from([(profile, crate::auth::L400Authority::Use)]),
    )
    .unwrap();
    assert!(f.change().is_err());
    f.no_effect();
}

#[test]
fn authority_revocation_after_intent_retains_plan_without_object_effect() {
    let f = Fixture::new();
    let path = f.path();
    let profile = f.session.as_ref().unwrap().context.identity.profile.clone();
    xattr::set(&path, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
    crate::auth::set_object_authorities(
        &path,
        &std::collections::HashMap::from([(profile.clone(), crate::auth::L400Authority::All)]),
    )
    .unwrap();
    assert!(
        f.observed("intent_published", move || {
            crate::auth::set_object_authorities(
                &path,
                &std::collections::HashMap::from([(profile, crate::auth::L400Authority::Use)]),
            )
            .map_err(io::Error::other)
        })
        .is_err()
    );
    assert_eq!(f.text(), b"old");
    assert_eq!(f.record(false)["next"], 0);
}

#[test]
fn externally_changed_preimage_is_retained_instead_of_overwritten() {
    let f = Fixture::new();
    let path = f.path();
    assert!(
        f.observed("intent_published", move || xattr::set(
            &path,
            crate::object::L400_TEXT_ATTR,
            b"other writer"
        ))
        .is_err()
    );
    assert_eq!(f.text(), b"other writer");
    assert_eq!(f.record(false)["next"], 0);
}

#[test]
fn held_descriptor_never_redirects_to_path_substituted_after_validation() {
    let f = Fixture::new();
    let path = f.path();
    let held = path.with_file_name("HELD");
    let original = path.clone();
    let retained = held.clone();
    assert!(
        f.observed("validated", move || {
            fs::rename(&original, &retained)?;
            fs::write(&original, b"replacement")
        })
        .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), b"replacement");
    assert!(
        xattr::get(&path, crate::object::L400_CHANGED_ATTR)
            .unwrap()
            .is_none()
    );
    assert_ne!(
        xattr::get(&held, crate::object::L400_CHANGED_ATTR)
            .unwrap()
            .unwrap(),
        b"1"
    );
    assert_eq!(f.record(false)["next"], 0);
}

#[test]
fn hardlinked_object_is_refused_before_journal_creation() {
    let f = Fixture::new();
    fs::hard_link(f.path(), f.root.join("QGPL/ALIAS")).unwrap();
    assert!(f.change().is_err());
    f.no_effect();
}

#[test]
fn concurrent_direct_producer_is_refused_while_original_gate_is_held() {
    let f = Fixture::new();
    let session = f.session.as_ref().unwrap();
    let context = session.context.clone();
    let lease = session.lifetime.clone();
    let root = f.root.clone();
    let path = f.path();
    let id = filesystem::object_id(&path).unwrap();
    let (published, ready) = std::sync::mpsc::channel();
    let (resume, paused) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        crate::storage::with_runtime_lifetime(&lease, || {
            crate::context::with_context(&context, || {
                filesystem::with_attribute_observer(
                    "intent_published",
                    move || {
                        published.send(()).unwrap();
                        paused
                            .recv_timeout(std::time::Duration::from_secs(2))
                            .map_err(io::Error::other)
                    },
                    || filesystem::change_text_as_original(&root, &path, &id, "QGPL", "thread"),
                )
            })
        })
        .unwrap()
    });
    ready
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    assert_eq!(f.change().unwrap_err().kind(), io::ErrorKind::WouldBlock);
    resume.send(()).unwrap();
    thread.join().unwrap().unwrap();
    assert_eq!(f.text(), b"thread");
    assert_eq!(f.files(true).len(), 1);
}

#[test]
fn logical_library_authority_is_rechecked_after_intent() {
    let f = Fixture::new();
    let path = f.root.join("QGPL");
    let profile = f.session.as_ref().unwrap().context.identity.profile.clone();
    xattr::set(&path, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
    crate::auth::set_object_authorities(
        &path,
        &std::collections::HashMap::from([(profile.clone(), crate::auth::L400Authority::Change)]),
    )
    .unwrap();
    assert!(
        f.observed("intent_published", move || {
            crate::auth::set_object_authorities(
                &path,
                &std::collections::HashMap::from([(profile, crate::auth::L400Authority::Use)]),
            )
            .map_err(io::Error::other)
        })
        .is_err()
    );
    assert_eq!(f.text(), b"old");
    assert_eq!(f.record(false)["next"], 0);
}

#[test]
fn fallback_object_id_is_recorded_without_minting_authority() {
    let f = Fixture::new();
    if xattr::get(f.path(), filesystem::ID_ATTR).unwrap().is_some() {
        xattr::remove(f.path(), filesystem::ID_ATTR).unwrap();
    }
    let expected = filesystem::object_id(&f.path()).unwrap();
    assert!(expected.starts_with("FS:"));
    f.change().unwrap();
    assert_eq!(filesystem::object_id(&f.path()).unwrap(), expected);
    let record = f.record(true);
    assert_eq!(
        record["actions"][0]["before"][filesystem::ID_ATTR],
        serde_json::Value::Null
    );
    assert_eq!(
        record["actions"][0]["values"][filesystem::ID_ATTR],
        serde_json::json!(expected.into_bytes())
    );
}

#[test]
fn changed_audit_bytes_do_not_authorize_removing_original_intent() {
    let f = Fixture::new();
    let root = f.root.clone();
    assert!(
        f.observed("audit_published", move || {
            let entry = fs::read_dir(root.join(".catalog-audit"))?.next().unwrap()?;
            fs::write(entry.path(), b"changed same-inode audit")
        })
        .is_err()
    );
    assert_eq!(f.record(false)["next"], 0);
    assert_eq!(f.files(true)[0].1, b"changed same-inode audit");
}

#[test]
fn changed_pending_bytes_are_retained_even_when_inode_is_unchanged() {
    let f = Fixture::new();
    let root = f.root.clone();
    assert!(
        f.observed("audit_published", move || {
            let entry = fs::read_dir(root.join(".catalog-pending"))?
                .next()
                .unwrap()?;
            fs::write(entry.path(), b"changed same-inode intent")
        })
        .is_err()
    );
    assert_eq!(f.files(false)[0].1, b"changed same-inode intent");
    assert_eq!(f.record(true)["next"], 1);
}

#[test]
fn real_command_preserves_256_unicode_character_text_limit() {
    let mut f = Fixture::new();
    let id = filesystem::object_id(&f.path()).unwrap();
    let text = "é".repeat(256);
    let request = |text: &str| Request {
        version: PROTOCOL_VERSION,
        command: "CHGOBJD".into(),
        arguments: crate::cl::tokenize(&format!(
            "OBJ(QGPL/NOTE) OBJTYPE(*PGM) OBJID({id}) TEXT('{text}')"
        ))
        .unwrap(),
        structured: true,
    };
    let response = f.session.as_mut().unwrap().execute(request(&text));
    assert_eq!(response.code, "CPF0000", "{response:?}");
    assert_eq!(f.text(), text.as_bytes());
    let too_long = "é".repeat(257);
    let response = f.session.as_mut().unwrap().execute(request(&too_long));
    assert_ne!(response.code, "CPF0000");
    assert_eq!(f.text(), text.as_bytes());
    assert_eq!(f.files(true).len(), 1);
    assert!(f.files(false).is_empty());
}

#[test]
fn substituted_intent_temporary_is_never_published_as_original() {
    let f = Fixture::new();
    let root = f.root.clone();
    assert!(
        f.observed("intent_before_rename", move || {
            let entry = fs::read_dir(root.join(".catalog-pending"))?
                .next()
                .unwrap()?;
            fs::rename(entry.path(), root.join(".catalog-pending/held-original"))?;
            fs::write(entry.path(), b"replacement temporary")
        })
        .is_err()
    );
    assert_eq!(f.text(), b"old");
    assert!(f.files(true).is_empty());
    let files = f.files(false);
    assert_eq!(files.len(), 2);
    assert!(files.iter().any(|(_, v)| v == b"replacement temporary"));
    assert!(
        !files
            .iter()
            .any(|(p, _)| p.extension().is_some_and(|e| e == "json"))
    );
}

#[test]
fn substituted_intent_after_rename_is_detected_before_attribute_effect() {
    let f = Fixture::new();
    let root = f.root.clone();
    assert!(
        f.observed("intent_after_rename", move || {
            let entry = fs::read_dir(root.join(".catalog-pending"))?
                .next()
                .unwrap()?;
            fs::rename(entry.path(), root.join(".catalog-pending/held-original"))?;
            fs::write(entry.path(), b"replacement intent")
        })
        .is_err()
    );
    assert_eq!(f.text(), b"old");
    assert!(f.files(true).is_empty());
    assert_eq!(f.files(false).len(), 2);
    assert!(
        f.files(false)
            .iter()
            .any(|(_, v)| v == b"replacement intent")
    );
}

#[test]
fn substituted_audit_temporary_cannot_replace_original_intent_as_evidence() {
    let f = Fixture::new();
    let root = f.root.clone();
    assert!(
        f.observed("audit_before_rename", move || {
            let entry = fs::read_dir(root.join(".catalog-audit"))?.next().unwrap()?;
            fs::rename(entry.path(), root.join(".catalog-audit/held-original"))?;
            fs::write(entry.path(), b"replacement audit temporary")
        })
        .is_err()
    );
    assert_eq!(f.text(), b"new");
    assert_eq!(f.record(false)["next"], 0);
    assert_eq!(f.files(true).len(), 2);
}

#[test]
fn substituted_audit_after_rename_is_not_accepted_as_completion() {
    let f = Fixture::new();
    let root = f.root.clone();
    assert!(
        f.observed("audit_after_rename", move || {
            let entry = fs::read_dir(root.join(".catalog-audit"))?.next().unwrap()?;
            fs::rename(entry.path(), root.join(".catalog-audit/held-original"))?;
            fs::write(entry.path(), b"replacement audit")
        })
        .is_err()
    );
    assert_eq!(f.text(), b"new");
    assert_eq!(f.record(false)["next"], 0);
    assert_eq!(f.files(true).len(), 2);
    assert!(f.files(true).iter().any(|(_, v)| v == b"replacement audit"));
}
