use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Local directory used by the legacy *SAVF API.
const SAVF_DIR: &str = "/var/lib/l400/savf";

/// Represents a *SAVF (Save File) object
#[derive(Debug, Clone)]
pub struct SavfInfo {
    pub name: String,
    pub library: String,
    pub size: u64,
    pub created: String,
    pub description: String,
}

/// Result of backup/restore operations
pub type SavResult<T> = Result<T, String>;

// Legacy callers pass a device selector. Reject unsupported devices before
// accessing the filesystem, so an old request cannot overwrite a local copy.
fn local_savf(name: &str, device: &str) -> SavResult<PathBuf> {
    if !matches!(device, "LOCAL" | "*LOCAL") {
        return Err("Only *LOCAL is supported for SAVF".to_string());
    }
    if matches!(name, "" | "." | "..") || name.contains(['/', '\0']) {
        return Err("Expected a local SAVF name".to_string());
    }
    Ok(Path::new(SAVF_DIR).join(format!("{name}.savf")))
}

/// Create a *SAVF (Save File) - backup target
pub fn create_savf(library: &str, name: &str, description: &str) -> SavResult<PathBuf> {
    let savf_path = local_savf(name, "LOCAL")?;
    let savf_dir = Path::new(SAVF_DIR);
    if !savf_dir.exists() {
        fs::create_dir_all(savf_dir).map_err(|e| format!("Error creating SAVF dir: {}", e))?;
    }

    // Create empty SAVF (will be populated during backup)
    let manifest = format!(
        "[savf]\nname = \"{}\"\nlibrary = \"{}\"\ndescription = \"{}\"\ncreated = \"{}\"\n",
        name, library, description, "2026-05-03"
    );

    fs::write(&savf_path, manifest).map_err(|e| format!("Error creating SAVF: {}", e))?;

    Ok(savf_path)
}

/// Save a library to *SAVF (SAVLIB command implementation)
pub fn savlib(library: &str, savf_name: &str, target: &str) -> SavResult<String> {
    let savf_path = local_savf(savf_name, target)?;
    let l400_root = std::env::var("L400_ROOT").unwrap_or_else(|_| "/l400".to_string());
    let lib_path = Path::new(&l400_root).join(library);

    if !lib_path.exists() {
        return Err(format!("Library {} not found", library));
    }

    // Create tar archive with xattrs for the library
    let tar_output = Command::new("tar")
        .args([
            "--xattrs",
            "--xattrs-include=*",
            "-czf",
            savf_path.to_str().unwrap(),
            lib_path.to_str().unwrap(),
        ])
        .output()
        .map_err(|e| format!("Error creating tar archive: {}", e))?;

    if !tar_output.status.success() {
        return Err(format!(
            "tar failed: {}",
            String::from_utf8_lossy(&tar_output.stderr)
        ));
    }

    // Update SAVF manifest as xattr instead of overwriting the archive
    let manifest = format!(
        "[savf]\nname = \"{}\"\nlibrary = \"{}\"\ncreated = \"{}\"\ntarget = \"{}\"\nsize = {}\n",
        savf_name,
        library,
        "2026-05-03",
        target,
        fs::metadata(&savf_path).map(|m| m.len()).unwrap_or(0)
    );
    let _ = crate::storage::write_string_attr(&savf_path, "user.l400.savf.manifest", &manifest);
    drop(tar_output); // Ensure tar process is complete

    Ok(format!("Library {} saved to {:?}", library, savf_path))
}

/// Restore a library from *SAVF (RSTLIB command implementation)
pub fn rstlib(savf_name: &str, target_library: &str, source: &str) -> SavResult<String> {
    let savf_path = local_savf(savf_name, source)?;
    if !savf_path.exists() {
        return Err(format!("SAVF {} not found", savf_name));
    }

    let l400_root = std::env::var("L400_ROOT").unwrap_or_else(|_| "/l400".to_string());
    let target_path = Path::new(&l400_root).join(target_library);

    // Extract tar archive with xattrs
    let tar_output = Command::new("tar")
        .args([
            "--xattrs",
            "--xattrs-include=*",
            "-xzf",
            savf_path.to_str().unwrap(),
            "-C",
            target_path.parent().unwrap().to_str().unwrap(),
        ])
        .output()
        .map_err(|e| format!("Error extracting tar archive: {}", e))?;

    if !tar_output.status.success() {
        return Err(format!(
            "tar failed: {}",
            String::from_utf8_lossy(&tar_output.stderr)
        ));
    }

    // Run CHKOBJINT to verify integrity
    let check_output = Command::new("l400")
        .args(["CHKOBJINT", &format!("OBJ({}/{})", target_library, "*ALL")])
        .output()
        .map_err(|e| format!("Error running CHKOBJINT: {}", e))?;

    if !check_output.status.success() {
        return Err(format!(
            "CHKOBJINT failed: {}",
            String::from_utf8_lossy(&check_output.stderr)
        ));
    }

    Ok(format!(
        "Library {} restored from {:?}",
        target_library, savf_path
    ))
}

/// Save object to *SAVF (SAVOBJ command implementation)
pub fn savobj(object: &str, library: &str, savf_name: &str, target: &str) -> SavResult<String> {
    let savf_path = local_savf(savf_name, target)?;
    let l400_root = std::env::var("L400_ROOT").unwrap_or_else(|_| "/l400".to_string());
    let obj_path = Path::new(&l400_root).join(library).join(object);

    if !obj_path.exists() {
        return Err(format!("Object {}/{} not found", library, object));
    }

    // Create tar archive with xattrs
    let tar_output = Command::new("tar")
        .args([
            "--xattrs",
            "--xattrs-include=*",
            "-czf",
            savf_path.to_str().unwrap(),
            obj_path.to_str().unwrap(),
        ])
        .output()
        .map_err(|e| format!("Error creating tar archive: {}", e))?;

    if !tar_output.status.success() {
        return Err(format!(
            "tar failed: {}",
            String::from_utf8_lossy(&tar_output.stderr)
        ));
    }

    Ok(format!(
        "Object {}/{} saved to {:?}",
        library, object, savf_path
    ))
}

/// List *SAVF files
pub fn list_savf() -> SavResult<Vec<SavfInfo>> {
    let mut savfs = Vec::new();
    let savf_dir = Path::new(SAVF_DIR);

    if savf_dir.exists()
        && let Ok(entries) = fs::read_dir(savf_dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "savf") {
                let name = path.file_stem().unwrap().to_string_lossy().to_string();

                let metadata = fs::metadata(&path).ok();
                let size = metadata.as_ref().map(|m| m.len()).unwrap_or(0);

                savfs.push(SavfInfo {
                    name: name.clone(),
                    library: "*ALL".to_string(),
                    size,
                    created: "2026-05-03".to_string(),
                    description: format!("SAVF: {}", name),
                });
            }
        }
    }

    Ok(savfs)
}

/// Execute CHKOBJINT to verify object integrity after restore
pub fn chkobjint(object: &str) -> SavResult<String> {
    let output = Command::new("l400")
        .args(["CHKOBJINT", &format!("OBJ({})", object)])
        .output()
        .map_err(|e| format!("Error running CHKOBJINT: {}", e))?;

    if output.status.success() {
        Ok("OK".to_string())
    } else {
        Err(format!(
            "CHKOBJINT failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_selectors_keep_the_original_save_file_location() {
        for device in ["LOCAL", "*LOCAL"] {
            assert_eq!(
                local_savf("MYLIB_SAV", device).unwrap(),
                Path::new("/var/lib/l400/savf/MYLIB_SAV.savf")
            );
        }
        for name in [
            "",
            ".",
            "..",
            "/tmp/SAVE",
            "../SAVE",
            "dir/SAVE",
            "bad\0name",
        ] {
            assert!(local_savf(name, "*LOCAL").is_err());
        }
    }

    #[test]
    fn unsupported_devices_never_fall_back_to_local_backups() {
        for device in ["", "*REMOTE", "REMOTE", "LOCAL2"] {
            let expected = Err("Only *LOCAL is supported for SAVF".to_string());
            assert_eq!(savlib("LIB", "SAVE", device), expected);
            assert_eq!(savobj("OBJ", "LIB", "SAVE", device), expected);
            assert_eq!(rstlib("SAVE", "LIB", device), expected);
        }
    }
}
