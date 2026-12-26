//! Special authorities for one selected installed operator. The complete
//! replacement is reviewed against the original identity and server revision.
use super::*;
use l400::service::Response;

const OPTIONS: [(&str, &str); 7] = [
    ("*AUDIT", "Review catalog changes and operator events"),
    ("*JOBCTL", "Hold or release a job queue with *CHANGE"),
    ("*SPLCTL", "Hold or release an output queue with *CHANGE"),
    ("*SECADM", "Display a named operator, excluding QSECOFR"),
    ("*SERVICE", "Review the support summary"),
    ("*IOSYSCFG", "Inspect current and proposed network settings"),
    ("*SAVSYS", "Verify a local save with its SHA256 receipt"),
];

type Selection = [bool; OPTIONS.len()];

fn list(items: Selection) -> String {
    let labels = items
        .into_iter()
        .zip(OPTIONS)
        .filter_map(|(on, (label, _))| on.then_some(label))
        .collect::<Vec<_>>();
    if labels.is_empty() {
        "*NONE".into()
    } else {
        labels.join(" ")
    }
}

pub(super) struct Authorities {
    profile: Profile,
    revision: u64,
    original: Selection,
    next: Selection,
    cursor: usize,
    review: bool,
}

impl Authorities {
    fn parse(row: &Profile, job: &str, reply: &Response) -> Option<Self> {
        let user = reply.session.as_ref()?;
        let [profiles, rights] = reply.tables.as_slice() else {
            return None;
        };
        if reply.code != "CPF0000"
            || job.is_empty()
            || user.job_id != job
            || user.uid != 0
            || user.profile != "QSECOFR"
            || profiles.columns != ["PROFILE", "UID", "STATUS", "ACCESS", "GROUP"]
            || rights.columns
                != [
                    "SPCAUT", "ACTIVE", "REVISION", "CHANGE", "ACTOR", "JOB", "TIME",
                ]
            || profiles.rows.len() != 1
            || rights.rows.len() != 1
            || Profile::parse(&profiles.rows[0]).as_ref()? != row
            || row.uid == 0
        {
            return None;
        }
        let [
            Some(raw),
            Some(active),
            Some(rev),
            Some(change),
            Some(actor),
            Some(source),
            Some(at),
        ] = rights.rows[0].as_slice()
        else {
            return None;
        };
        let revision = rev.parse::<u64>().ok()?;
        let selected = OPTIONS.map(|(key, _)| raw.split_ascii_whitespace().any(|s| s == key));
        let enabled = row.status == "ENABLED" && raw != "*NONE";
        if rev != &revision.to_string()
            || list(selected) != *raw
            || active != if enabled { "*YES" } else { "*NO" }
        {
            return None;
        }
        if change.is_empty() {
            if !actor.is_empty() || !source.is_empty() || !at.is_empty() || raw != "*NONE" {
                return None;
            }
        } else if !(1..=revision).contains(&change.parse::<u64>().ok()?)
            || actor != "QSECOFR"
            || source.len() != 32
            || !source.bytes().all(|b| b.is_ascii_hexdigit())
            || at.parse::<u64>().ok()? == 0
        {
            return None;
        }
        Some(Self {
            profile: row.clone(),
            revision,
            original: selected,
            next: selected,
            cursor: 0,
            review: false,
        })
    }

    pub(super) fn draw(&self, frame: &mut Frame, area: Rect) -> &'static str {
        let mut lines = vec![
            Line::styled(
                if self.review {
                    "Confirm Operator Authorities"
                } else {
                    "Special Authorities"
                },
                STYLE_TITLE,
            ),
            Line::from(format!(
                "Profile {:<10}  UID {}  {}  Revision {}",
                self.profile.name, self.profile.uid, self.profile.status, self.revision
            )),
            Line::from(""),
            Line::from("  Now  New   Authority   Permitted action"),
        ];
        let mark = |on| if on { " X " } else { "   " };
        for (i, (name, hint)) in OPTIONS.iter().enumerate() {
            let focus = self.cursor == i && !self.review;
            let prefix = if focus { ">" } else { " " };
            let style = if focus {
                STYLE_INPUT_ACTIVE
            } else if self.next[i] != self.original[i] {
                STYLE_WARNING
            } else {
                STYLE_NORMAL
            };
            lines.push(Line::styled(
                format!(
                    "{prefix} {}  [{}]  {name:<11} {hint}",
                    mark(self.original[i]),
                    mark(self.next[i])
                ),
                style,
            ));
        }
        lines.push(Line::from(""));
        lines.push(Line::from(
            "Changes apply to open sessions. Object permissions remain in force.",
        ));
        if self.profile.status != "ENABLED" {
            lines.push(Line::styled(
                "Inactive profile. Only removal of all assignments is available.",
                STYLE_WARNING,
            ));
        }
        frame.render_widget(Paragraph::new(lines).style(STYLE_NORMAL), area);
        if self.review {
            "F10=Apply  F12=Cancel"
        } else {
            "Up/Dn  Space=Toggle  F8=Clear all  Enter=Review  F12=Cancel"
        }
    }
}

impl InstalledProfiles {
    pub(super) fn inspect_authorities(&mut self) {
        let Some((row, job)) = self.rows.get(self.cursor).zip(self.job.as_deref()) else {
            return;
        };
        if row.uid == 0 || row.status == "PENDING" {
            self.message =
                "Select an enrolled operator. Console authority cannot be assigned.".into();
            return;
        }
        if self.session.snapshot().runtime_job_id.as_deref() != Some(job) {
            self.message = ERROR.into();
            return;
        }
        self.authorities = self
            .session
            .execute_runtime("DSPUSRPRF", &[format!("USRPRF({})", row.name)])
            .ok()
            .and_then(|r| Authorities::parse(row, job, &r));
        self.message = if self.authorities.is_some() {
            String::new()
        } else {
            ERROR.into()
        };
    }

    pub(super) fn edit_authorities(&mut self, key: KeyCode, cancel: bool) {
        let Some(form) = self.authorities.as_mut() else {
            return;
        };
        self.message.clear();
        if cancel {
            self.authorities = None;
            self.message = "Change cancelled.".into();
        } else if form.review {
            if key == KeyCode::F(10) {
                let args = vec![
                    format!("USRPRF({})", form.profile.name),
                    format!("UID({})", form.profile.uid),
                    format!("SPCAUT({})", list(form.next)),
                    format!("REVISION({})", form.revision),
                    "CONFIRM(*YES)".into(),
                ];
                self.apply_profile("CHGUSRPRF", args);
            }
        } else {
            match key {
                KeyCode::Up => form.cursor = form.cursor.saturating_sub(1),
                KeyCode::Down => form.cursor = (form.cursor + 1).min(OPTIONS.len() - 1),
                KeyCode::F(8) => form.next.fill(false),
                KeyCode::Char(' ') if form.profile.status == "ENABLED" => {
                    form.next[form.cursor] = !form.next[form.cursor]
                }
                KeyCode::Enter if form.next != form.original => form.review = true,
                KeyCode::Enter => self.message = "No changes to review.".into(),
                _ => {}
            }
        }
    }
}
