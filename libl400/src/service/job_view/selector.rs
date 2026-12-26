//! A qualifier narrows an existing authorized job lookup. It never selects a UID.
use std::io;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobSelector {
    number: u64,
    qualifiers: Option<(String, String)>,
}

impl std::str::FromStr for JobSelector {
    type Err = io::Error;

    fn from_str(text: &str) -> io::Result<Self> {
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "JOB requires number or number/user/name",
            )
        };
        let mut parts = text.split('/');
        let number = parts.next().ok_or_else(invalid)?;
        if !number.bytes().all(|b| b.is_ascii_digit()) || number.len() > 20 {
            return Err(invalid());
        }
        let number = number.parse::<u64>().map_err(|_| invalid())?;
        if number == 0 {
            return Err(invalid());
        }
        let qualifiers = match (parts.next(), parts.next(), parts.next()) {
            (None, None, None) => None,
            (Some(user), Some(name), None) => {
                for part in [user, name] {
                    crate::object::validate_object_name(part).map_err(|_| invalid())?;
                }
                Some((user.to_ascii_uppercase(), name.to_ascii_uppercase()))
            }
            _ => return Err(invalid()),
        };
        Ok(Self { number, qualifiers })
    }
}

impl JobSelector {
    pub fn number(&self) -> u64 {
        self.number
    }
    pub fn matches(&self, number: u64, user: &str, name: &str) -> bool {
        self.number == number
            && self
                .qualifiers
                .as_ref()
                .is_none_or(|(u, n)| user.eq_ignore_ascii_case(u) && name.eq_ignore_ascii_case(n))
    }
}

impl std::fmt::Display for JobSelector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some((user, name)) = &self.qualifiers {
            write!(f, "{:06}/{user}/{name}", self.number)
        } else {
            write!(f, "{}", self.number)
        }
    }
}

impl super::JobView {
    pub fn qualified_name(&self) -> String {
        format!("{:06}/{}/{}", self.number, self.user, self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn qualifiers_must_match_both_names_and_the_full_durable_number() {
        for bad in [
            "",
            "0",
            "0/U/J",
            "-1",
            "+1",
            "1/U",
            "1//J",
            "1/U/",
            "1/U/J/X",
            "1/U/J)",
            "1/*ALL/J",
            "18446744073709551616",
        ] {
            assert!(bad.parse::<JobSelector>().is_err(), "{bad}");
        }
        let selector = "42/user/job".parse::<JobSelector>().unwrap();
        assert_eq!(selector.to_string(), "000042/USER/JOB");
        assert!(selector.matches(42, "USER", "JOB"));
        assert!(!selector.matches(43, "USER", "JOB"));
        assert!(!selector.matches(42, "ME", "JOB"));
        assert!(!selector.matches(42, "USER", "OTHER"));
        assert_eq!(
            "12345678/X/Y".parse::<JobSelector>().unwrap().to_string(),
            "12345678/X/Y"
        );
    }
}
