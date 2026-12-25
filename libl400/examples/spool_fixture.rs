//! Offline synthetic fixtures only; never opens a real output destination.
use l400::{
    auth::{self, L400Authority},
    object,
    spool::{Actor, Destination, Receipt, State, Store},
};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 3 {
        return Err(
            "Usage: spool_fixture <seed|revoke|restore|replace|effect|reconcile> <synthetic-root>"
                .into(),
        );
    }
    let root = Path::new(&args[2]);
    let marker = root.join(".synthetic-spool-fixture");
    if !fs::symlink_metadata(&marker)?.is_file() || fs::read(&marker)? != b"linux400-test-only" {
        return Err("Explicit synthetic marker required".into());
    }
    let queue = root.join("QSYS/FIXOUTQ");
    let rights = |producer| {
        auth::set_object_authorities(
            &queue,
            &[
                ("ROOT".into(), L400Authority::All),
                ("COMPILEUSER".into(), producer),
                ("NOBODY".into(), L400Authority::Use),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
    };
    let mode = args[1].as_str();
    match mode {
        "seed" => {
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&queue)?;
            xattr::set(&queue, "user.l400.objtype", b"*OUTQ")?;
            xattr::set(&queue, object::L400_ID_ATTR, b"synthetic-spool-outq")?;
            xattr::set(&queue, object::L400_OWNER_ATTR, b"ROOT")?;
            xattr::set(&queue, object::L400_OWNER_UID_ATTR, b"0")?;
            auth::set_object_authorities(
                &root.join("QSYS"),
                &[("*PUBLIC".into(), L400Authority::Use)].into(),
            )
            .map_err(io::Error::other)?;
            rights(L400Authority::Change).map_err(io::Error::other)?;
        }
        "ownership-profiles" => {
            for (name, uid) in [("COMPILEUSER", 1001), ("NOBODY", 65534), ("ROOT", 0)] {
                let path = root.join("QSYS").join(name);
                if l400::identity::user_name(uid)?
                    .as_deref()
                    .map(str::to_ascii_uppercase)
                    .as_deref()
                    != Some(name)
                {
                    return Err("Synthetic UID/name binding missing".into());
                }
                if !path.exists() {
                    fs::write(&path, [])?;
                }
                xattr::set(&path, "user.l400.objtype", b"*USRPRF")?;
                xattr::set(
                    &path,
                    auth::L400_PROFILE_UID_ATTR,
                    uid.to_string().as_bytes(),
                )?;
                xattr::set(&path, object::L400_OWNER_ATTR, b"ROOT")?;
                auth::set_object_authorities(
                    &path,
                    &[
                        ("ROOT".into(), L400Authority::All),
                        ("COMPILEUSER".into(), L400Authority::Change),
                        ("NOBODY".into(), L400Authority::Change),
                        ("*PUBLIC".into(), L400Authority::Exclude),
                    ]
                    .into(),
                )
                .map_err(io::Error::other)?;
            }
        }
        "revoke" => rights(L400Authority::Exclude).map_err(io::Error::other)?,
        "restore" => rights(L400Authority::Change).map_err(io::Error::other)?,
        "grant-library" => auth::set_object_authorities(
            &root.join("QSYS"),
            &[
                ("COMPILEUSER".into(), L400Authority::All),
                ("*PUBLIC".into(), L400Authority::Use),
            ]
            .into(),
        )
        .map_err(io::Error::other)?,
        "grant-producer" => rights(L400Authority::All).map_err(io::Error::other)?,
        "batch-program" => {
            let program = root.join("QSYS/DEFPROBE");
            fs::copy("/opt/class_limits_probe", &program)?;
            object::catalog_object(&program, "*PGM", Some("ELF"), None)
                .map_err(io::Error::other)?;
            l400::storage::write_toolchain_manifest(
                &program,
                "c400c",
                env!("CARGO_PKG_VERSION"),
                None,
            )
            .map_err(io::Error::other)?;
            for path in [
                &program,
                &root.join("QSYS/QBATCH"),
                &root.join("QSYS/QBATCHSBS"),
            ] {
                auth::set_object_authorities(
                    path,
                    &[
                        ("COMPILEUSER".into(), L400Authority::All),
                        ("*PUBLIC".into(), L400Authority::Use),
                    ]
                    .into(),
                )
                .map_err(io::Error::other)?;
            }
        }
        "replace-jobq" | "replace-sbsd" | "restore-jobq" | "restore-sbsd" => {
            let subsystem = mode.ends_with("sbsd");
            let target = root
                .join("QSYS")
                .join(if subsystem { "QBATCHSBS" } else { "QBATCH" });
            let saved = root.join(if subsystem {
                ".fixture-sbsd-id"
            } else {
                ".fixture-jobq-id"
            });
            if mode.starts_with("replace") {
                let id = xattr::get(&target, object::L400_ID_ATTR)?
                    .ok_or("Fixture persistent ID required")?;
                l400::persistence::atomic_write(&saved, &id, 0o600)?;
                xattr::set(
                    &target,
                    object::L400_ID_ATTR,
                    b"synthetic-replaced-batch-id",
                )?;
            } else {
                xattr::set(&target, object::L400_ID_ATTR, &fs::read(saved)?)?;
            }
        }
        mode if mode.starts_with("legacy-definition-") => {
            // Synthetic historical v1 payload and admitted policy only, exclusive lease.
            let number: u64 = mode.trim_start_matches("legacy-definition-").parse()?;
            let store = l400::scheduler::Scheduler::open(&root.join(".scheduler"))?;
            let mut state = store.snapshot()?.clone();
            let job = state
                .jobs
                .get(&number)
                .ok_or("Synthetic queued job required")?;
            if job.state != l400::scheduler::JobState::Queued {
                return Err("Queued job required".into());
            }
            let policy = job
                .policy
                .as_ref()
                .ok_or("Synthetic policy required")?
                .clone();
            let binding = job.binding.as_ref().ok_or("Admitted binding required")?;
            if state
                .jobs
                .values()
                .filter(|j| {
                    j.policy
                        .as_ref()
                        .is_some_and(|p| p.jobd.spec == policy.jobd.spec)
                })
                .count()
                != 1
            {
                return Err("Unique synthetic definition target required".into());
            }
            let (library, name) = policy
                .jobd
                .spec
                .split_once('/')
                .ok_or("Qualified fixture definition required")?;
            object::validate_object_name(library).map_err(io::Error::other)?;
            object::validate_object_name(name).map_err(io::Error::other)?;
            let path = root.join(library).join(name);
            let bytes = fs::read(&path)?;
            if l400::spool::digest(&bytes) != policy.jobd.digest {
                return Err("Fixture definition digest mismatch".into());
            }
            let mut value: serde_json::Value = serde_json::from_slice(&bytes)?;
            if value["version"] != 2
                || value["queue"] != binding.queue
                || value["queue_id"] != binding.queue_id
            {
                return Err("Exact v2 synthetic dependency required".into());
            }
            value["version"] = 1.into();
            value
                .as_object_mut()
                .ok_or("Object required")?
                .remove("queue_id");
            let bytes = serde_json::to_vec(&value)?;
            fs::write(&path, &bytes)?;
            state
                .jobs
                .get_mut(&number)
                .unwrap()
                .policy
                .as_mut()
                .unwrap()
                .jobd
                .digest = l400::spool::digest(&bytes);
            l400::persistence::atomic_write(
                &root.join(".scheduler/state.json"),
                &serde_json::to_vec(&state)?,
                0o600,
            )?;
            drop(store);
        }
        mode if mode.starts_with("legacy-starting-") => {
            // Exclusive scheduler lease proves the disposable service is stopped.
            let number: u64 = mode.trim_start_matches("legacy-starting-").parse()?;
            let store = l400::scheduler::Scheduler::open(&root.join(".scheduler"))?;
            let mut state = store.snapshot()?.clone();
            if state
                .jobs
                .get(&number)
                .is_none_or(|job| job.state != l400::scheduler::JobState::Queued)
            {
                return Err("Queued synthetic legacy target required".into());
            }
            state.version = 3;
            state.catalog_queues.clear();
            state.catalog_subsystems.clear();
            for job in state.jobs.values_mut() {
                job.binding = None;
            }
            let job = state.jobs.get_mut(&number).unwrap();
            job.state = l400::scheduler::JobState::Starting;
            job.process = None;
            job.result = None;
            l400::persistence::atomic_write(
                &root.join(".scheduler/state.json"),
                &serde_json::to_vec(&state)?,
                0o600,
            )?;
            drop(store);
        }
        "release-batch-offline" => {
            // Fault/recovery fixture only: caller stops the disposable daemon.
            let path = root.join(".scheduler/state.json");
            let mut state: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)?;
            state["queues"]["QBATCH"]["held"] = serde_json::json!(false);
            l400::persistence::atomic_write(&path, &serde_json::to_vec(&state)?, 0o600)?;
        }
        "replace-class" => xattr::set(
            root.join("QSYS/BOUNDCLS"),
            object::L400_ID_ATTR,
            b"replaced-class",
        )?,
        "replace" => xattr::set(&queue, object::L400_ID_ATTR, b"replaced-synthetic-outq")?,
        "effect-service" => {
            // Offline recovery fixture, not authentication evidence. Writer
            // ownership was established by a real peer in the native harness.
            let mut store = Store::open(&root.join(".spool"))?;
            let actor = store
                .writers()?
                .iter()
                .find(|w| w.name == "AUTHWTR")
                .ok_or("Missing authenticated fixture writer")?
                .owner
                .clone();
            store.start_writer("AUTHWTR")?;
            let (claim, file) = store
                .claim("AUTHWTR")?
                .ok_or("No ready recovery fixture spool")?;
            let directory = root.join(".spool/synthetic-output");
            if !fs::symlink_metadata(&directory)?.is_dir() {
                return Err("Existing private synthetic output directory required".into());
            }
            let bytes = serde_json::to_vec(
                &serde_json::json!({"version":1,"receipt":{"writer":"AUTHWTR","claim":claim},"actor":actor,"content":file.content}),
            )?;
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(directory.join(format!("{}.json", claim.number)))?;
            output.write_all(&bytes)?;
            output.sync_all()?;
            fs::File::open(&directory)?.sync_all()?;
            println!("effect-service {} {}", file.number, claim.number);
            // Deliberately leave the durable claim without acknowledgement.
        }
        "effect" => {
            let mut store = Store::open(&root.join(".spool"))?;
            let owner = Actor {
                uid: 0,
                profile: "ROOT".into(),
                session: l400::scheduler::SessionId::try_from(
                    "11111111111111111111111111111111".to_string(),
                )?,
                job: None,
            };
            store.configure_writer(
                "FIXWRITER",
                "synthetic-spool-outq",
                owner,
                Destination::Synthetic {
                    name: "FIXSINK".into(),
                },
            )?;
            store.start_writer("FIXWRITER")?;
            let (claim, spool) = store
                .claim("FIXWRITER")?
                .ok_or("No ready synthetic spool")?;
            // Durable claim precedes this create-new fixture effect. No ack:
            // the next owner must retain the uncertain attempt without replay.
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(root.join("synthetic-output"))?;
            file.write_all(spool.content.as_bytes())?;
            file.sync_all()?;
            fs::File::open(root)?.sync_all()?;
            let receipt = Receipt {
                writer: "FIXWRITER".into(),
                claim,
            };
            l400::persistence::atomic_write(
                &root.join("synthetic-receipt.json"),
                &serde_json::to_vec(&receipt)?,
                0o600,
            )?;
            println!("effect {}", spool.number);
        }
        "reconcile" => {
            let mut store = Store::open(&root.join(".spool"))?;
            let receipt: Receipt =
                serde_json::from_slice(&fs::read(root.join("synthetic-receipt.json"))?)?;
            let bytes = fs::read(root.join("synthetic-output"))?;
            if store.file(receipt.claim.spool)?.state != State::Interrupted
                || l400::spool::digest(&bytes) != receipt.claim.digest
            {
                return Err("Fixture effect/claim mismatch".into());
            }
            if store.claim("FIXWRITER").is_ok() {
                return Err("Uncertain writer incorrectly resumed".into());
            }
            let mut wrong = receipt.clone();
            wrong.claim.number += 1;
            if store.reconcile("FIXWRITER", Some(wrong)).is_ok() {
                return Err("Incorrect receipt accepted".into());
            }
            store.reconcile("FIXWRITER", Some(receipt.clone()))?;
            if fs::read(root.join("synthetic-output"))? != bytes
                || store.file(receipt.claim.spool)?.state != State::Delivered
            {
                return Err("Reconciliation rewrote effect".into());
            }
            println!("reconciled {}", receipt.claim.spool);
        }
        _ => return Err("Unsupported synthetic fixture mode".into()),
    }
    Ok(())
}
