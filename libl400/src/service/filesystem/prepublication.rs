//! Pure preparation shared by the catalog writer and offline capture. This
//! contains data only, never a journal action, authority grant or executable plan.
use super::*;
pub(crate) struct Payload<'a> {
    pub(crate) destination: PathBuf,
    pub(crate) kind: &'a str,
    pub(crate) attribute: &'a str,
    pub(crate) text: &'a str,
    pub(crate) bytes: &'a [u8],
    pub(crate) command: &'a str,
}
impl<'a> Payload<'a> {
    pub(crate) fn prepare(
        root: &Path,
        destination: &Path,
        kind: &'a str,
        attribute: &'a str,
        text: &'a str,
        bytes: &'a [u8],
        command: &'a str,
    ) -> io::Result<Self> {
        let destination = relative(root, destination)?;
        if destination.as_os_str().is_empty()
            || destination
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(invalid("Invalid catalog destination before staging"));
        }
        if !crate::zfs::validate_objtype(kind) {
            return Err(invalid("Invalid catalog object type before staging"));
        }
        Ok(Self {
            destination,
            kind,
            attribute,
            text,
            bytes,
            command,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preparation_preserves_payload_and_existing_contract_without_io() {
        let bytes = b" {\"version\":1} \n";
        let p = Payload::prepare(
            Path::new("/own"),
            Path::new("/own/APP/DEF"),
            "*JOBD",
            "JOBD",
            "text",
            bytes,
            "L400CRTJOBD",
        )
        .unwrap();
        assert_eq!(p.destination, Path::new("APP/DEF"));
        assert_eq!(p.bytes, bytes);
        assert_eq!(
            (p.kind, p.attribute, p.text, p.command),
            ("*JOBD", "JOBD", "text", "L400CRTJOBD")
        );
        for target in ["/else/DEF", "/own", "/own/APP/../DEF"] {
            assert!(
                Payload::prepare(
                    Path::new("/own"),
                    Path::new(target),
                    "*JOBD",
                    "JOBD",
                    "",
                    bytes,
                    "CRT"
                )
                .is_err()
            );
        }
        assert!(
            Payload::prepare(
                Path::new("/own"),
                Path::new("/own/APP/DEF"),
                "*UNKNOWN",
                "JOBD",
                "",
                bytes,
                "CRT"
            )
            .is_err()
        );
    }
}
