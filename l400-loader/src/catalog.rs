//! Seed the namespace registry before attaching policy hooks.
//! The caller holds the shared catalog-root lock through scan and attachment.
use anyhow::{Context, Result, ensure};
use std::{collections::HashSet, fs, os::unix::fs::MetadataExt, path::Path};

fn identity(meta: &fs::Metadata) -> [u64; 2] {
    let dev = meta.dev();
    [
        meta.ino(),
        u64::from((libc::major(dev) << 20) | libc::minor(dev)),
    ]
}

pub fn scan(root: &Path, mut record: impl FnMut([u64; 2]) -> Result<()>) -> Result<usize> {
    let root_meta = fs::symlink_metadata(root).context("Catálogo kernel no disponible")?;
    ensure!(
        root_meta.is_dir() && !root_meta.is_symlink(),
        "El catálogo debe ser un directorio real"
    );
    let mut pending = vec![(root.to_path_buf(), 0_u16)];
    let mut visited = HashSet::new();
    let mut count = 0;
    while let Some((path, depth)) = pending.pop() {
        ensure!(depth <= 256, "Jerarquía de catálogo demasiado profunda");
        let meta = fs::symlink_metadata(&path)?;
        if meta.is_symlink() {
            continue;
        }
        let key = identity(&meta);
        if !visited.insert(key) {
            continue;
        }
        let tag = match xattr::get(&path, "user.l400.objtype") {
            Ok(value) => value,
            Err(error) if error.raw_os_error() == Some(libc::EOPNOTSUPP) => None,
            Err(error) => {
                return Err(error).with_context(|| format!("Atributos de {}", path.display()));
            }
        };
        if meta.is_dir() {
            for entry in fs::read_dir(&path)? {
                pending.push((entry?.path(), depth + 1));
            }
        }
        let after = fs::symlink_metadata(&path)?;
        ensure!(
            !after.is_symlink() && identity(&after) == key,
            "Catálogo modificado durante la carga"
        );
        if tag.is_some() {
            record(key)?;
            count += 1;
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_tags_and_deduplicates_inodes_without_following_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path().join("LIB");
        fs::create_dir(&lib).unwrap();
        xattr::set(&lib, "user.l400.objtype", b"*LIB").unwrap();
        let file = lib.join("PGM");
        fs::write(&file, b"program").unwrap();
        xattr::set(&file, "user.l400.objtype", b"").unwrap();
        fs::hard_link(&file, lib.join("ALIAS")).unwrap();
        std::os::unix::fs::symlink(dir.path(), lib.join("LOOP")).unwrap();
        fs::write(lib.join("NATIVE"), b"native").unwrap();
        let mut keys = Vec::new();
        assert_eq!(
            scan(dir.path(), |key| {
                keys.push(key);
                Ok(())
            })
            .unwrap(),
            2
        );
        assert!(keys.contains(&identity(&fs::metadata(&lib).unwrap())));
        assert!(keys.contains(&identity(&fs::metadata(&file).unwrap())));
        assert!(scan(&lib.join("LOOP"), |_| Ok(())).is_err());
        assert!(scan(dir.path(), |_| anyhow::bail!("map full")).is_err());
    }
}
