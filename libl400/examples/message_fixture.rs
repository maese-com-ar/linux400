//! Offline synthetic ACL fixture only. Refuses to replace an existing queue.
use l400::{
    auth::{L400_AUTH_ATTR, L400_AUTH_MANIFEST_ATTR, L400_AUTH_VERSION_ATTR, L400Authority},
    auth_granular::Grant,
    object,
};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};
fn install(path: &Path, document: serde_json::Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(&document)?;
    let mut flat = vec![];
    for entry in document["users"].as_array().unwrap() {
        let grant: Grant = serde_json::from_value(entry["grant"].clone())?;
        let level = grant.projection();
        flat.push(format!("{}:{level}", entry["profile"].as_str().unwrap()));
        flat.push(format!("UID:{}:{level}", entry["uid"].as_u64().unwrap()));
    }
    flat.push("*PUBLIC:*EXCLUDE".into());
    let flat = flat.join(",");
    let hash: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    xattr::set(path, "user.l400.auth.granular", &bytes)?;
    xattr::set(path, L400_AUTH_ATTR, flat.as_bytes())?;
    xattr::set(path, L400_AUTH_VERSION_ATTR, b"4")?;
    xattr::set(
        path,
        L400_AUTH_MANIFEST_ATTR,
        format!("version=4;granular={hash};flat={flat}").as_bytes(),
    )
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 3 {
        return Err(
            "Usage: message_fixture <seed|revoke-sender|revoke-operator> <synthetic-root>".into(),
        );
    }
    let root = Path::new(&args[2]);
    let marker = root.join(".synthetic-message-fixture");
    if fs::symlink_metadata(&marker)?.file_type().is_symlink()
        || fs::read(&marker)? != b"linux400-test-only"
    {
        return Err("Explicit synthetic fixture marker required".into());
    }
    if args[1] == "replace-uiq-id" || args[1] == "replace-tui-order-id" {
        let path = root.join(if args[1] == "replace-uiq-id" {
            "QGPL/UIQ"
        } else {
            "QGPL/TUILE"
        });
        if object::describe_object(&path)?.objtype != "*DTAQ"
            || fs::symlink_metadata(&path)?.file_type().is_symlink()
        {
            return Err("Only explicit synthetic UIQ is permitted".into());
        }
        xattr::set(
            &path,
            object::L400_ID_ATTR,
            if args[1] == "replace-uiq-id" {
                b"synthetic-uiq-replaced".as_slice()
            } else {
                b"synthetic-tui-le-replaced".as_slice()
            },
        )?;
        return Ok(());
    }
    if args[1] == "fingerprint-qsysopr" {
        let path = root.join("QSYS/QSYSOPR");
        let mut keys = xattr::list(&path)?.collect::<Vec<_>>();
        keys.sort();
        let mut hash = Sha256::new();
        for key in keys {
            use std::os::unix::ffi::OsStrExt;
            let name = key.as_bytes();
            hash.update((name.len() as u64).to_be_bytes());
            hash.update(name);
            let bytes = xattr::get(&path, &key)?.unwrap_or_default();
            hash.update((bytes.len() as u64).to_be_bytes());
            hash.update(bytes);
        }
        let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        println!("{digest}");
        return Ok(());
    }
    if matches!(
        args[1].as_str(),
        "seed-batch" | "seed-batch-waits" | "seed-batch-spool" | "seed-escape"
    ) {
        let programs: &[(&str, &str)] = if args[1] == "seed-escape" {
            &[
                ("ESCLEAF", "escape_leaf"),
                ("ESCMID", "escape_mid"),
                ("ESCCATCH", "escape_catch"),
                ("ESCPROG", "escape_program"),
                ("ESCPREC", "escape_precedence"),
            ]
        } else if args[1] == "seed-batch" {
            &[("BATCHINQ", "native_cl_batch")]
        } else if args[1] == "seed-batch-spool" {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            let mut marker = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(root.join(".synthetic-spool-fixture"))?;
            marker.write_all(b"linux400-test-only")?;
            marker.sync_all()?;
            &[("BATCHSPL", "native_cl_batch_spool")]
        } else {
            &[
                ("WAITREVOKE", "native_cl_wait_revoke"),
                ("WAITCRASH", "native_cl_wait_crash"),
            ]
        };
        for (name, binary) in programs {
            let path = root.join("QGPL").join(name);
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)?;
            std::io::copy(
                &mut fs::File::open(Path::new("/opt").join(binary))?,
                &mut file,
            )?;
            file.sync_all()?;
            object::catalog_object(
                &path,
                "*PGM",
                Some("CLP"),
                Some("Synthetic job wait program"),
            )?;
            xattr::set(&path, object::L400_OWNER_ATTR, b"COMPILEUSER")?;
            xattr::set(&path, object::L400_OWNER_UID_ATTR, b"1001")?;
            l400::auth::set_object_authorities(
                &path,
                &[
                    ("COMPILEUSER".into(), L400Authority::All),
                    ("*PUBLIC".into(), L400Authority::Exclude),
                ]
                .into(),
            )?;
            l400::storage::write_toolchain_manifest(&path, "clc", env!("CARGO_PKG_VERSION"), None)?;
        }
        return Ok(());
    }
    if args[1] == "seed-plan" {
        let path = root.join("QSYS/PLANMSG");
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        object::catalog_object(
            &path,
            "*MSGQ",
            Some("MSGQ"),
            Some("Synthetic legacy authority proposal fixture"),
        )?;
        xattr::set(&path, object::L400_OWNER_ATTR, b"ROOT")?;
        xattr::set(&path, object::L400_OWNER_UID_ATTR, b"0")?;
        xattr::set(&path, object::L400_ID_ATTR, b"synthetic-native-plan-msgq")?;
        l400::auth::set_object_authorities(
            &path,
            &[
                ("ROOT".into(), L400Authority::All),
                ("COMPILEUSER".into(), L400Authority::All),
                ("NOBODY".into(), L400Authority::All),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )?;
        return Ok(());
    }
    if matches!(
        args[1].as_str(),
        "fingerprint-plan" | "revoke-plan-admin" | "corrupt-plan"
    ) {
        let path = root.join("QSYS/PLANMSG");
        if xattr::get(&path, object::L400_ID_ATTR)?.as_deref()
            != Some(b"synthetic-native-plan-msgq")
        {
            return Err("Refusing non-plan fixture".into());
        }
        if args[1] == "revoke-plan-admin" {
            l400::auth::set_object_authorities(
                &path,
                &[
                    ("ROOT".into(), L400Authority::All),
                    ("COMPILEUSER".into(), L400Authority::Use),
                    ("NOBODY".into(), L400Authority::All),
                    ("*PUBLIC".into(), L400Authority::Exclude),
                ]
                .into(),
            )?;
        } else if args[1] == "corrupt-plan" {
            let file = root.join(".migration-plans/native-plan.json");
            let metadata = fs::symlink_metadata(&file)?;
            use std::os::unix::fs::MetadataExt;
            if !metadata.is_file() || metadata.nlink() != 1 {
                return Err("Refusing aliased plan fixture".into());
            }
            fs::write(file, b"{}")?;
        } else {
            let mut hash = Sha256::new();
            let mut keys = xattr::list(&path)?.collect::<Vec<_>>();
            keys.sort();
            for key in keys {
                use std::os::unix::ffi::OsStrExt;
                let name = key.as_bytes();
                hash.update((name.len() as u64).to_be_bytes());
                hash.update(name);
                let value = xattr::get(&path, &key)?.unwrap_or_default();
                hash.update((value.len() as u64).to_be_bytes());
                hash.update(value);
            }
            println!(
                "{}",
                hash.finalize()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            );
        }
        return Ok(());
    }
    let path = root.join("QSYS/FIXMSG");
    if args[1] == "seed" {
        // This probe creates only its own synthetic named object, never QSYSOPR.
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        object::catalog_object(
            &path,
            "*MSGQ",
            Some("MSGQ"),
            Some("Synthetic message authority fixture"),
        )?;
        xattr::set(&path, object::L400_OWNER_ATTR, b"ROOT")?;
        xattr::set(&path, object::L400_OWNER_UID_ATTR, b"0")?;
        xattr::set(&path, object::L400_ID_ATTR, b"synthetic-native-msgq")?;
        let doc = serde_json::json!({"version":1,"object_id":"synthetic-native-msgq","owner":"ROOT","owner_uid":0,"users":[{"uid":1001,"profile":"COMPILEUSER","grant":Grant::message_sender()},{"uid":65534,"profile":"NOBODY","grant":Grant::legacy(L400Authority::Change)}],"groups":[],"public":Grant::legacy(L400Authority::Exclude)});
        install(&path, doc)?;
    } else {
        let bytes = xattr::get(&path, "user.l400.auth.granular")?.ok_or("Missing fixture")?;
        let mut doc: serde_json::Value = serde_json::from_slice(&bytes)?;
        if (doc["object_id"] != "synthetic-native-msgq"
            && !(args[1] == "restore-queue-id"
                && doc["object_id"] == "synthetic-native-msgq-replaced"))
            || doc["owner"] != "ROOT"
        {
            return Err("Refusing non-fixture object".into());
        }
        if matches!(args[1].as_str(), "replace-queue-id" | "restore-queue-id") {
            let id = if args[1] == "replace-queue-id" {
                "synthetic-native-msgq-replaced"
            } else {
                "synthetic-native-msgq"
            };
            doc["object_id"] = id.into();
            xattr::set(&path, object::L400_ID_ATTR, id.as_bytes())?;
            install(&path, doc)?;
            return Ok(());
        }
        let index = match args[1].as_str() {
            "revoke-sender" | "restore-sender" => 0,
            "revoke-operator" | "read-only-operator" | "restore-operator" | "admin-operator" => 1,
            _ => return Err("Unsupported fixture operation".into()),
        };
        let level = match args[1].as_str() {
            "read-only-operator" => L400Authority::Use,
            "restore-operator" => L400Authority::Change,
            "admin-operator" => L400Authority::All,
            _ => L400Authority::Exclude,
        };
        doc["users"][index]["grant"] = serde_json::to_value(if args[1] == "restore-sender" {
            Grant::message_sender()
        } else {
            Grant::legacy(level)
        })?;
        install(&path, doc)?;
    }
    Ok(())
}
