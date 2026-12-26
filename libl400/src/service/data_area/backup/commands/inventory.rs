//! List operator-owned names and filesystem metadata only. Never derive a
//! trusted receipt from the same bytes which an operator wants to verify.
use super::*;
use std::{collections::BTreeSet, os::unix::fs::MetadataExt};

const PAGE: usize = 128;
const HELP: &str = "Use WRKSAVF SAVF(*ALL) AFTER(name) or WRKSAVF SAVF(name).";
const UNAVAILABLE: &str = "Save inventory unavailable. Check the private repository and retry.";

#[derive(Default, Debug, PartialEq)]
struct Filter {
    exact: Option<String>,
    after: Option<String>,
}

fn filter(arguments: &[String]) -> io::Result<Filter> {
    let mut name = None;
    let mut after = None;
    for arg in arguments {
        let (key, raw) = crate::cl::named_argument(arg)
            .ok()
            .flatten()
            .ok_or_else(|| bad(HELP))?;
        let value = crate::cl::decode_value(&raw).to_ascii_uppercase();
        match key.as_str() {
            "SAVF" if name.is_none() && (value == "*ALL" || valid_name(&value)) => {
                name = Some(value)
            }
            "AFTER" if after.is_none() && valid_name(&value) => after = Some(value),
            _ => return Err(bad(HELP)),
        }
    }
    let exact = name.filter(|v| v != "*ALL");
    if exact.is_some() && after.is_some() {
        return Err(bad(HELP));
    }
    Ok(Filter { exact, after })
}

fn page(dir: &Path, selection: Filter) -> io::Result<(ResultTable, Option<String>)> {
    let mut table = ResultTable {
        columns: ["SAVF", "MODIFIED_UTC", "BYTES", "STATUS"]
            .map(String::from)
            .into(),
        rows: vec![],
    };
    let pinned = match private_dir(dir) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((table, None)),
        Err(e) => return Err(e),
    };
    let before = super::super::stamp(&pinned.metadata()?);
    let mut names = BTreeSet::new();
    let mut more = false;
    for item in fs::read_dir(dir)? {
        if crate::cancellation::requested() {
            return Err(bad(UNAVAILABLE));
        }
        let filename = item?.file_name();
        let Some(name) = filename.to_str().and_then(|s| s.strip_suffix(".savf")) else {
            continue;
        };
        if !valid_name(name)
            || selection
                .exact
                .as_deref()
                .is_some_and(|exact| name != exact)
            || selection
                .after
                .as_deref()
                .is_some_and(|after| name <= after)
        {
            continue;
        }
        names.insert(name.to_owned());
        if names.len() > PAGE {
            names.pop_last();
            more = true;
        }
    }
    let next = names.last().filter(|_| more).cloned();
    for name in names {
        // No open, content inspection, checksum calculation or link traversal.
        let metadata = fs::symlink_metadata(dir.join(format!("{name}.savf")))?;
        let private = metadata.is_file()
            && metadata.nlink() == 1
            && metadata.uid() == unsafe { libc::geteuid() }
            && metadata.mode() & 0o7777 == 0o600
            && (1..=mixed::MAX_SIZE).contains(&metadata.len());
        let (stamp, bytes, status) = if private {
            (
                Some(crate::service::system_values::utc_timestamp(
                    metadata.mtime(),
                )?),
                Some(metadata.len().to_string()),
                "UNCHECKED",
            )
        } else {
            (None, None, "REJECTED")
        };
        table
            .rows
            .push(vec![Some(name), stamp, bytes, Some(status.into())]);
    }
    same_dir(&pinned, dir)?;
    if before != super::super::stamp(&pinned.metadata()?) {
        return Err(bad(UNAVAILABLE));
    }
    Ok((table, next))
}

pub(super) fn execute(session: &Session, request: &Request) -> io::Result<Response> {
    let root = &session.context.root;
    let filter = filter(&request.arguments)?;
    let lease = private_dir(root)?;
    crate::service::require_component_catalog_ready(root)?;
    let (table, more) = page(&root.join(".save-files"), filter).map_err(|_| bad(UNAVAILABLE))?;
    same_dir(&lease, root)?;
    authorize(session, "WRKSAVF")?;
    crate::service::require_component_catalog_ready(root)?;
    let mut message = if table.rows.is_empty() {
        "No matching save files.".to_owned()
    } else {
        "Use DSPSAVF with the original SHA256 receipt to verify contents.".into()
    };
    if let Some(name) = &more {
        message.push_str(&format!("\nMore entries. Use WRKSAVF AFTER({name})"));
    }
    if !request.structured && !table.rows.is_empty() {
        message.push('\n');
        message.push_str(&table.display());
    }
    let mut response = Response::status("CPF0000", message);
    if request.structured {
        response.tables.push(table);
        if let Some(name) = more {
            response.tables.push(ResultTable {
                columns: vec!["AFTER".into()],
                rows: vec![vec![Some(name)]],
            });
        }
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{OpenOptionsExt, symlink};

    #[test]
    fn filter_accepts_only_bounded_unambiguous_names() {
        assert_eq!(filter(&[]).unwrap(), Filter::default());
        assert_eq!(
            filter(&["SAVF(*all)".into(), "AFTER(abc1)".into()]).unwrap(),
            Filter {
                exact: None,
                after: Some("ABC1".into())
            }
        );
        for args in [
            "SAVF()",
            "SAVF(../abc)",
            "SAVF(*ALL) SAVF(A)",
            "AFTER(A) AFTER(B)",
            "AFTER(3)",
            "SAVF(X) AFTER(A)",
            "SAVF(A2345678901)",
            "SAVF(*)",
            "NAME(A)",
            "SAVF(A*)",
            "SHA256(X)",
            "AFTER()",
        ] {
            assert!(
                filter(
                    &args
                        .split_whitespace()
                        .map(String::from)
                        .collect::<Vec<_>>()
                )
                .is_err(),
                "{args}"
            );
        }
    }

    #[test]
    fn inventory_is_ordered_bounded_and_never_follows_a_link_or_exposes_a_digest() {
        use std::io::Write;
        let parent = tempfile::tempdir().unwrap();
        let path = parent.path().join("saves");
        assert!(page(&path, Filter::default()).unwrap().0.rows.is_empty());
        assert!(!path.exists());
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        for i in (0..PAGE + 2).rev() {
            let mut f = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(path.join(format!("A{i:04}.savf")))
                .unwrap();
            f.write_all(b"untrusted private bytes").unwrap();
        }
        let private = path.join("A0000.savf");
        symlink(&private, path.join("LINK.savf")).unwrap();
        fs::hard_link(&private, path.join("OTHER.savf")).unwrap();
        fs::create_dir(path.join("DIR.savf")).unwrap();
        fs::write(path.join(".staging"), b"secret").unwrap();
        let (first, after) = page(&path, Filter::default()).unwrap();
        assert_eq!(first.rows.len(), PAGE);
        assert_eq!(first.rows[0][3].as_deref(), Some("REJECTED"));
        assert_eq!(first.rows[1][3].as_deref(), Some("UNCHECKED"));
        assert_eq!(first.rows[1][2].as_deref(), Some("23"));
        assert_eq!(after.as_deref(), Some("A0127"));
        let (last, next) = page(&path, Filter { after, exact: None }).unwrap();
        assert!(next.is_none());
        assert_eq!(last.rows.len(), 5);
        assert_eq!(last.rows[0][0].as_deref(), Some("A0128"));
        for row in &last.rows[2..] {
            assert!(row[1].is_none() && row[2].is_none());
            assert_eq!(row[3].as_deref(), Some("REJECTED"));
        }
        let (one, _) = page(&path, filter(&["SAVF(a0128)".into()]).unwrap()).unwrap();
        assert_eq!(one.rows, last.rows[..1]);
        assert!(!one.display().contains("private"));
        let alias = parent.path().join("other");
        symlink(&path, &alias).unwrap();
        assert!(page(&alias, Filter::default()).is_err());
    }
}
