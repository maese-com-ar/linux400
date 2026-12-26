//! File overrides processed from the current call to its ancestors, then job.
use super::*;

const MAX_OVERRIDES: usize = 128;
type Level = BTreeMap<String, FileOverride>;

#[derive(Clone, Default)]
struct FileOverride {
    target: Option<String>,
    member: Option<String>,
    position: Option<String>,
}

pub(super) struct Overrides {
    job: Level,
    calls: Vec<Level>,
}

impl Default for Overrides {
    fn default() -> Self {
        Self {
            job: Level::new(),
            calls: vec![Level::new()],
        }
    }
}

impl Overrides {
    fn count(&self) -> usize {
        self.job.len() + self.calls.iter().map(Level::len).sum::<usize>()
    }

    fn level(&self, level: Option<usize>) -> &Level {
        level.map_or(&self.job, |index| &self.calls[index])
    }

    fn level_mut(&mut self, level: Option<usize>) -> &mut Level {
        level.map_or(&mut self.job, |index| &mut self.calls[index])
    }

    fn effective(&self, file: &str, level: Option<usize>) -> FileOverride {
        let mut result = FileOverride::default();
        let mut file = file.to_string();
        let levels = level
            .into_iter()
            .flat_map(|last| self.calls[..=last].iter().rev())
            .chain(std::iter::once(&self.job));
        for entries in levels {
            if let Some(value) = entries.get(&file) {
                if let Some(target) = &value.target {
                    file = target
                        .rsplit('/')
                        .next()
                        .expect("validated target")
                        .to_string();
                    result.target = Some(target.clone());
                }
                if value.member.is_some() {
                    result.member.clone_from(&value.member);
                }
                if value.position.is_some() {
                    result.position.clone_from(&value.position);
                }
            }
        }
        result
    }
}

fn required<'a>(fields: &'a BTreeMap<String, String>, key: &str) -> Result<&'a str> {
    fields
        .get(key)
        .map(String::as_str)
        .ok_or_else(|| invalid(format!("{key} is required")))
}

fn file_spec(value: &str) -> Result<String> {
    match value.split_once('/') {
        Some((library, file)) => Ok(format!(
            "{}/{}",
            if matches!(library, "*LIBL" | "*CURLIB") {
                library.to_string()
            } else {
                name(library)?
            },
            name(file)?
        )),
        None => name(value),
    }
}

impl Job {
    pub(crate) fn enter_call(&mut self) {
        self.overrides.calls.push(Level::new());
    }
    pub(crate) fn leave_call(&mut self) {
        // The console is always level one. Unwinding never removes its overrides.
        assert!(self.overrides.calls.len() > 1);
        self.overrides.calls.pop();
    }

    pub(super) fn overridden_open(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(BTreeMap<String, String>, bool)> {
        let spec = file_spec(required(fields, "FILE")?)?;
        let file = spec.rsplit('/').next().expect("validated file");
        let overridden = self
            .overrides
            .effective(file, Some(self.overrides.calls.len() - 1));
        let mut effective = fields.clone();
        if let Some(target) = overridden.target {
            effective.insert("FILE".into(), target);
            effective.remove("LIB");
        }
        if let Some(member) = overridden.member {
            effective.insert("MBR".into(), member);
        }
        Ok((effective, overridden.position.as_deref() == Some("*END")))
    }
}

pub(super) fn execute(job: &mut Job, command: &str, raw: &str) -> Result<CommandOutput> {
    let fields = crate::cl::parse_fields(raw).map_err(|e| invalid(e.to_string()))?;
    let allowed: &[&str] = match command {
        "OVRDBF" => &["FILE", "TOFILE", "MBR", "OVRSCOPE", "POSITION"],
        "DLTOVR" => &["FILE", "LVL"],
        "DSPOVR" => &["FILE", "LVL", "MRGOVR"],
        _ => return Err(invalid("Unknown override command")),
    };
    if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid("Unsupported override parameter"));
    }
    let current = job.overrides.calls.len() - 1;
    let scope = if command == "OVRDBF" {
        "OVRSCOPE"
    } else {
        "LVL"
    };
    let level = match required(&fields, scope)? {
        "*JOB" => None,
        "*CALLLVL" if command == "OVRDBF" => Some(current),
        "*" if command != "OVRDBF" => Some(current),
        raw if command == "DSPOVR" => Some(
            raw.parse::<usize>()
                .ok()
                .filter(|level| (1..=current + 1).contains(level))
                .ok_or_else(|| invalid("LVL requires *JOB, * or an active call level"))?
                - 1,
        ),
        _ => {
            return Err(invalid(format!(
                "Unsupported {scope}; activation-group scopes are not implemented"
            )));
        }
    };
    if command == "OVRDBF" {
        let file = name(required(&fields, "FILE")?)?;
        let target = match fields.get("TOFILE").map(String::as_str).unwrap_or("*FILE") {
            "*FILE" => None,
            value => Some(file_spec(value)?),
        };
        let member = fields
            .get("MBR")
            .map(|value| {
                if value == "*FIRST" {
                    Ok(value.clone())
                } else {
                    name(value)
                }
            })
            .transpose()?;
        let position = fields
            .get("POSITION")
            .map(|value| match value.as_str() {
                "*NONE" | "*START" | "*END" => Ok(value.clone()),
                _ => Err(invalid("POSITION supports *NONE, *START or *END")),
            })
            .transpose()?;
        if job.overrides.count() >= MAX_OVERRIDES && !job.overrides.level(level).contains_key(&file)
        {
            return Err(invalid("Job override limit reached"));
        }
        job.overrides.level_mut(level).insert(
            file,
            FileOverride {
                target,
                member,
                position,
            },
        );
        return Ok("File override set".to_string().into());
    }
    let selection = fields.get("FILE").map(String::as_str).unwrap_or("*ALL");
    if command == "DLTOVR" {
        required(&fields, "FILE")?;
        let entries = job.overrides.level_mut(level);
        if selection == "*ALL" {
            entries.clear();
        } else {
            let files = selection
                .split_whitespace()
                .map(name)
                .collect::<Result<Vec<_>>>()?;
            if files.is_empty() || files.iter().any(|file| !entries.contains_key(file)) {
                return Err(invalid(
                    "Override not found at specified level; no overrides deleted",
                ));
            }
            for file in files {
                entries.remove(&file);
            }
        }
        return Ok("File overrides deleted".to_string().into());
    }
    let merged = match fields.get("MRGOVR").map(String::as_str).unwrap_or("*NO") {
        "*NO" => false,
        "*YES" => true,
        _ => return Err(invalid("MRGOVR requires *YES or *NO")),
    };
    let file = if selection == "*ALL" {
        None
    } else {
        Some(name(selection)?)
    };
    let mut rows = Vec::new();
    let mut add = |file: &str, value: &FileOverride, scope: &str, level: String| {
        rows.push(
            [
                file.to_string(),
                value.target.clone().unwrap_or("*FILE".into()),
                value.member.clone().unwrap_or_default(),
                scope.to_string(),
                value.position.clone().unwrap_or("*NONE".into()),
                level,
            ]
            .into_iter()
            .map(Some)
            .collect(),
        );
    };
    if merged {
        let names = job
            .overrides
            .job
            .keys()
            .chain(
                level
                    .into_iter()
                    .flat_map(|last| job.overrides.calls[..=last].iter().flat_map(Level::keys)),
            )
            .filter(|key| file.as_ref().is_none_or(|file| file == *key))
            .collect::<std::collections::BTreeSet<_>>();
        for key in names {
            add(
                key,
                &job.overrides.effective(key, level),
                "*MERGED",
                level.map_or("*JOB".into(), |n| (n + 1).to_string()),
            );
        }
    } else {
        // LVL(*) lists all currently applicable levels. Numeric LVL selects one.
        let levels: Vec<Option<usize>> = if fields["LVL"] == "*" {
            (0..=current)
                .rev()
                .map(Some)
                .chain(std::iter::once(None))
                .collect()
        } else {
            vec![level]
        };
        for level in levels {
            for (key, value) in job.overrides.level(level) {
                if file.as_ref().is_none_or(|file| file == key) {
                    add(
                        key,
                        value,
                        if level.is_some() { "*CALLLVL" } else { "*JOB" },
                        level.map_or("*JOB".into(), |n| (n + 1).to_string()),
                    );
                }
            }
        }
    }
    let table = ResultTable {
        columns: ["FILE", "TOFILE", "MBR", "OVRSCOPE", "POSITION", "LEVEL"]
            .into_iter()
            .map(String::from)
            .collect(),
        rows,
    };
    Ok(CommandOutput {
        message: table.display(),
        tables: vec![table],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(target: Option<&str>, member: Option<&str>, position: Option<&str>) -> FileOverride {
        FileOverride {
            target: target.map(String::from),
            member: member.map(String::from),
            position: position.map(String::from),
        }
    }
    #[test]
    fn parent_and_job_values_merge_after_inner_redirects() {
        let mut overrides = Overrides::default();
        overrides.calls[0].insert("B".into(), entry(Some("QGPL/C"), Some("PARENT"), None));
        overrides.calls.push(Level::from([(
            "A".into(),
            entry(Some("QGPL/B"), None, Some("*END")),
        )]));
        overrides
            .job
            .insert("C".into(), entry(None, Some("JOB"), None));
        let effective = overrides.effective("A", Some(1));
        assert_eq!(effective.target.as_deref(), Some("QGPL/C"));
        assert_eq!(effective.member.as_deref(), Some("JOB"));
        assert_eq!(effective.position.as_deref(), Some("*END"));
        overrides.calls.pop();
        assert!(overrides.effective("A", Some(0)).target.is_none());
        assert_eq!(
            overrides.effective("B", Some(0)).member.as_deref(),
            Some("JOB")
        );
        assert_eq!(overrides.count(), 2);
    }
    #[test]
    fn none_and_start_explicitly_reset_inherited_end_position() {
        let mut overrides = Overrides::default();
        overrides.calls[0].insert("A".into(), entry(None, None, Some("*START")));
        overrides
            .calls
            .push(Level::from([("A".into(), entry(None, None, Some("*END")))]));
        assert_eq!(
            overrides.effective("A", Some(1)).position.as_deref(),
            Some("*START")
        );
        overrides
            .job
            .insert("A".into(), entry(None, None, Some("*NONE")));
        assert_eq!(
            overrides.effective("A", Some(1)).position.as_deref(),
            Some("*NONE")
        );
    }
}
