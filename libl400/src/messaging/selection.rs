//! Shared read selection. A filter does not authorize or acknowledge a message.
use super::{Inquiry, Kind, invalid};
use std::io;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    kind: Option<Kind>,
    attended: Option<bool>,
    minimum_severity: u8,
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
        })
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
        )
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
