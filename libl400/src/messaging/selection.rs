//! Shared read selection. A filter does not authorize or acknowledge a message.
use super::{Inquiry, Kind, invalid};
use std::io;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    kind: Option<Kind>,
    attended: Option<bool>,
    minimum_severity: u8,
    answered: Option<bool>,
}
impl Selection {
    pub fn parse(kind: &str, attendance: &str, severity: &str) -> io::Result<Self> {
        let kind = match kind {
            "*ALL" => None,
            "*INFO" => Some(Kind::Informational),
            "*DIAG" => Some(Kind::Diagnostic),
            "*INQ" => Some(Kind::Inquiry),
            _ => return Err(invalid("Invalid message type selection")),
        };
        let attended = match attendance {
            "*ALL" => None,
            "*YES" => Some(true),
            "*NO" => Some(false),
            _ => return Err(invalid("Invalid message attendance selection")),
        };
        if severity.is_empty()
            || severity.len() > 2
            || !severity.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(invalid("SEV selection requires decimal0..99"));
        }
        let minimum_severity = severity.parse::<u8>().map_err(invalid)?;
        Ok(Self {
            kind,
            attended,
            minimum_severity,
            answered: None,
        })
    }
    /// Reply state and acknowledgment are independent. A reply can still be
    /// waiting for receipt. Never silently change the meaning of ATTENDED.
    pub fn with_reply_status(mut self, value: &str) -> io::Result<Self> {
        self.answered = match value {
            "*ALL" => None,
            "*PENDING" => Some(false),
            "*ANSWERED" => Some(true),
            _ => return Err(invalid("Invalid inquiry reply status")),
        };
        if self.answered.is_some() {
            if self.kind.is_some_and(|kind| kind != Kind::Inquiry) {
                return Err(invalid("Reply status selects inquiry messages only"));
            }
            if self.answered == Some(false) && self.attended == Some(true) {
                return Err(invalid("Pending inquiries cannot be acknowledged"));
            }
            self.kind = Some(Kind::Inquiry);
        }
        Ok(self)
    }
    pub fn matches_reply(&self, answered: bool) -> bool {
        self.answered.is_none_or(|expected| expected == answered)
    }

    pub fn is_unfiltered(&self) -> bool {
        *self == Self::default()
    }
    pub fn matches_fields(&self, kind: Kind, attended: bool, severity: u8) -> bool {
        severity <= 99
            && severity >= self.minimum_severity
            && self.kind.is_none_or(|k| k == kind)
            && self.attended.is_none_or(|a| a == attended)
    }
    pub fn matches(&self, message: &Inquiry) -> bool {
        self.matches_fields(
            message.kind,
            message.acknowledgement.is_some(),
            message.severity,
        ) && self.matches_reply(message.reply.is_some())
    }
    /// Canonical read arguments; omit neutral fields for legacy request stability.
    pub fn arguments(&self) -> Vec<String> {
        let mut args = vec![];
        if let Some(kind) = self.kind {
            args.push(format!(
                "MSGTYPE({})",
                match kind {
                    Kind::Inquiry => "*INQ",
                    Kind::Informational => "*INFO",
                    Kind::Diagnostic => "*DIAG",
                }
            ));
        }
        if let Some(attended) = self.attended {
            args.push(format!(
                "ATTENDED({})",
                if attended { "*YES" } else { "*NO" }
            ));
        }
        if self.minimum_severity != 0 {
            args.push(format!("SEV({})", self.minimum_severity));
        }
        if let Some(answered) = self.answered {
            args.push(format!(
                "STATUS({})",
                if answered { "*ANSWERED" } else { "*PENDING" }
            ));
        }
        args
    }
    pub fn summary(&self) -> String {
        let args = self.arguments();
        if args.is_empty() {
            "All types / attendance / severities".into()
        } else {
            args.join(" ")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn answered_inquiries_can_be_unattended_and_do_not_remain_pending() {
        let all = Selection::parse("*ALL", "*NO", "0").unwrap();
        let pending = all.with_reply_status("*PENDING").unwrap();
        let answered = all.with_reply_status("*ANSWERED").unwrap();
        assert!(pending.matches_reply(false) && !pending.matches_reply(true));
        assert!(answered.matches_reply(true) && !answered.matches_reply(false));
        assert_eq!(
            pending.arguments(),
            ["MSGTYPE(*INQ)", "ATTENDED(*NO)", "STATUS(*PENDING)"]
        );
        assert!(answered.matches_fields(Kind::Inquiry, false, 0));
        assert!(!answered.matches_fields(Kind::Informational, false, 0));
        assert_eq!(all.with_reply_status("*ALL").unwrap(), all);
        assert!(all.with_reply_status("*OTHER").is_err());
        for (kind, attendance) in [("*INFO", "*NO"), ("*DIAG", "*ALL"), ("*INQ", "*YES")] {
            assert!(
                Selection::parse(kind, attendance, "0")
                    .unwrap()
                    .with_reply_status("*PENDING")
                    .is_err()
            );
        }
    }
    #[test]
    fn type_attendance_and_inclusive_severity_have_independent_intersection() {
        let kinds = [
            ("*INQ", Kind::Inquiry),
            ("*INFO", Kind::Informational),
            ("*DIAG", Kind::Diagnostic),
        ];
        for query_kind in ["*ALL", "*INQ", "*INFO", "*DIAG"] {
            for query_attended in ["*ALL", "*YES", "*NO"] {
                for minimum in [0, 1, 40, 99] {
                    let selection =
                        Selection::parse(query_kind, query_attended, &minimum.to_string()).unwrap();
                    for (name, kind) in kinds {
                        for attended in [false, true] {
                            for severity in 0..=100 {
                                let expected = severity <= 99
                                    && severity >= minimum
                                    && (query_kind == "*ALL" || query_kind == name)
                                    && (query_attended == "*ALL"
                                        || attended == (query_attended == "*YES"));
                                assert_eq!(
                                    selection.matches_fields(kind, attended, severity),
                                    expected
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn strict_selector_rejects_ambiguous_inputs_and_roundtrips_canonical_arguments() {
        for invalid in [
            "", "-1", "+1", "100", "000", " 1", "1 ", "1.0", "*ALL", "١", "1\n",
        ] {
            assert!(
                Selection::parse("*ALL", "*ALL", invalid).is_err(),
                "{invalid:?}"
            );
        }
        assert!(Selection::parse("*ESCAPE", "*ALL", "0").is_err());
        assert!(Selection::parse("*ALL", "YES", "0").is_err());
        assert!(
            Selection::parse("*ALL", "*ALL", "00")
                .unwrap()
                .is_unfiltered()
        );
        assert!(Selection::default().arguments().is_empty());
        assert_eq!(
            Selection::parse("*DIAG", "*NO", "09").unwrap().arguments(),
            ["MSGTYPE(*DIAG)", "ATTENDED(*NO)", "SEV(9)"]
        );
    }
}
