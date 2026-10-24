use std::fs;
use std::path::Path;

/// Pure version-chain planning; never an installed inventory or permission to apply.
pub mod planning;

#[derive(Debug, Clone)]
pub struct PtfRecord {
    pub timestamp: String,
    pub ptf_id: String,
    pub user: String,
    pub action: String, // APPLY, ROLLBACK
    pub result: String, // success, failed
    pub build_id: String,
}

#[derive(Debug, Clone)]
pub struct PtfPackage {
    pub id: String,
    pub name: String,
    pub version: String,
    pub origin_version: String,
    pub target_version: String,
    pub release_date: String,
    pub description: String,
}

/// Read PTF audit log
pub fn read_ptf_history() -> Result<Vec<PtfRecord>, String> {
    let audit_path = Path::new("/var/log/l400/ptf-audit.log");
    if !audit_path.exists() {
        return Ok(Vec::new());
    }

    let content =
        fs::read_to_string(audit_path).map_err(|e| format!("Failed to read audit log: {e}"))?;

    let mut records = Vec::new();
    for line in content.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 6 {
            records.push(PtfRecord {
                timestamp: parts[0].to_string(),
                ptf_id: parts[1].to_string(),
                user: parts[2].to_string(),
                action: parts[3].to_string(),
                result: parts[4].to_string(),
                build_id: parts[5..].join(" "),
            });
        }
    }

    Ok(records)
}

/// List pending PTFs from cache directory
pub fn list_pending_ptfs() -> Result<Vec<PtfPackage>, String> {
    let cache_dir = Path::new("/var/cache/l400/ptf");
    if !cache_dir.exists() {
        return Ok(Vec::new());
    }

    let mut packages = Vec::new();
    if let Ok(entries) = fs::read_dir(cache_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir()
                || path
                    .extension()
                    .is_some_and(|ext| ext == "tar.gz" || ext == "tgz")
            {
                // Try to read manifest
                let manifest_path = if path.is_dir() {
                    path.join("manifest.toml")
                } else {
                    // For archives, we'd need to extract - skip for now
                    continue;
                };

                if manifest_path.exists()
                    && let Ok(content) = fs::read_to_string(&manifest_path)
                    && let Some(id) = extract_toml_value(&content, "package.id")
                {
                    let name = extract_toml_value(&content, "package.name")
                        .unwrap_or_else(|| "Unknown".to_string());
                    let target_version = extract_toml_value(&content, "package.version")
                        .unwrap_or_else(|| "Unknown".to_string());

                    packages.push(PtfPackage {
                        id,
                        name,
                        version: target_version.clone(),
                        origin_version: extract_toml_value(&content, "package.origin_version")
                            .unwrap_or_default(),
                        target_version,
                        release_date: extract_toml_value(&content, "package.release_date")
                            .unwrap_or_default(),
                        description: extract_toml_value(&content, "package.description")
                            .unwrap_or_default(),
                    });
                }
            }
        }
    }

    Ok(packages)
}

/// Extract value from TOML content, supporting both dotted keys (package.id = "...")
/// and section-based keys ([package] \n id = "...")
fn extract_toml_value(content: &str, key: &str) -> Option<String> {
    // Handle dotted key format: package.id = "value"
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with(&format!("{key} = "))
            && let Some(start) = line.find('"')
            && let Some(end) = line.rfind('"')
            && start != end
        {
            return Some(line[start + 1..end].to_string());
        }
    }

    // Handle section-based format: [package] \n id = "value"
    if let Some((section, subkey)) = key.split_once('.') {
        let mut in_section = false;
        for line in content.lines() {
            let line = line.trim();
            if line == format!("[{section}]") {
                in_section = true;
                continue;
            }
            if in_section {
                if line.starts_with('[') {
                    // Entered a new section
                    break;
                }
                if line.starts_with(&format!("{subkey} = "))
                    && let Some(start) = line.find('"')
                    && let Some(end) = line.rfind('"')
                    && start != end
                {
                    return Some(line[start + 1..end].to_string());
                }
            }
        }
    }
    None
}

/// A package identifier is a single opaque cache token, never a filesystem path.
fn validate_ptf_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 128
        || id == "."
        || id == ".."
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
    {
        return Err("Invalid PTF identifier: expected one ASCII token of1..128 bytes".into());
    }
    Ok(())
}

const APPLY_UNAVAILABLE: &str = "PTF application unavailable: trusted signature, reviewed installed inventory and recoverable apply are not implemented; no changes performed";
const ROLLBACK_UNAVAILABLE: &str = "PTF rollback unavailable: verified installed inventory and recoverable rollback are not implemented; no changes performed";
const CHECK_UNAVAILABLE: &str = "PTF readiness unavailable: trusted signature, installed requirements and recoverable maintenance are not implemented; no precheck or scripts executed";

/// Reject before any effects until signed, authorized and recoverable application exists.
/// Confirmation expresses intent; it cannot substitute for those prerequisites.
pub fn apply_ptf(ptf_id: &str, confirm: bool) -> Result<String, String> {
    validate_ptf_id(ptf_id)?;
    if !confirm {
        return Err("CONFIRM(*YES) requerido para aplicar PTF".into());
    }
    Err(APPLY_UNAVAILABLE.into())
}

/// Never claim rollback success without an installed inventory and recovery contract.
pub fn rollback_ptf(ptf_id: &str, confirm: bool) -> Result<String, String> {
    validate_ptf_id(ptf_id)?;
    if !confirm {
        return Err("CONFIRM(*YES) requerido para rollback de PTF".into());
    }
    Err(ROLLBACK_UNAVAILABLE.into())
}

/// Unsigned staging integrity does not establish operational readiness.
/// In particular, a purported pre-check script is never a substitute for trust.
pub fn check_ptf(ptf_id: &str) -> Result<String, String> {
    validate_ptf_id(ptf_id)?;
    Err(CHECK_UNAVAILABLE.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_confirmation_is_required_but_does_not_authorize_effects() {
        assert!(
            apply_ptf("PTF0001", false)
                .unwrap_err()
                .contains("CONFIRM(*YES)")
        );
        assert!(
            rollback_ptf("PTF0001", false)
                .unwrap_err()
                .contains("CONFIRM(*YES)")
        );
        assert_eq!(apply_ptf("PTF0001", true).unwrap_err(), APPLY_UNAVAILABLE);
        assert_eq!(
            rollback_ptf("PTF0001", true).unwrap_err(),
            ROLLBACK_UNAVAILABLE
        );
    }

    #[test]
    fn path_control_utf8_and_ambiguous_identifiers_fail_before_any_operation() {
        for id in [
            "",
            ".",
            "..",
            "/tmp/fixture",
            "../fixture",
            "a/b",
            "a\\b",
            "PTF 1",
            "PTF\nAPPLY",
            "PTF\0",
            "PTFé",
            " PTF",
            "PTF ",
        ] {
            for confirm in [false, true] {
                assert!(
                    apply_ptf(id, confirm)
                        .unwrap_err()
                        .starts_with("Invalid PTF identifier"),
                    "{id:?}"
                );
                assert!(
                    rollback_ptf(id, confirm)
                        .unwrap_err()
                        .starts_with("Invalid PTF identifier"),
                    "{id:?}"
                );
            }
            assert!(
                check_ptf(id)
                    .unwrap_err()
                    .starts_with("Invalid PTF identifier"),
                "{id:?}"
            );
        }
    }

    #[test]
    fn valid_tokens_and_maximum_length_still_require_trust_and_recovery() {
        for id in [
            "PTF0001".to_string(),
            "ptf_1.2+dev-3".to_string(),
            "a".repeat(128),
        ] {
            assert_eq!(apply_ptf(&id, true).unwrap_err(), APPLY_UNAVAILABLE);
            assert_eq!(rollback_ptf(&id, true).unwrap_err(), ROLLBACK_UNAVAILABLE);
            assert_eq!(check_ptf(&id).unwrap_err(), CHECK_UNAVAILABLE);
        }
        let too_long = "a".repeat(129);
        assert!(
            apply_ptf(&too_long, true)
                .unwrap_err()
                .starts_with("Invalid PTF identifier")
        );
        assert!(
            rollback_ptf(&too_long, true)
                .unwrap_err()
                .starts_with("Invalid PTF identifier")
        );
        assert!(
            check_ptf(&too_long)
                .unwrap_err()
                .starts_with("Invalid PTF identifier")
        );
    }

    #[test]
    fn precheck_cannot_report_a_package_ready_or_replace_trust_with_scripts() {
        let result = check_ptf("PTFREADY").unwrap_err();
        assert_eq!(result, CHECK_UNAVAILABLE);
        assert!(result.contains("no precheck or scripts executed"));
    }
}
