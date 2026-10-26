use super::*;
const SOURCE: &str = include_str!("../../../cob400_compiler/tests/record_programs/scanrec.cob");
const CONFIG: &[u8] = include_bytes!("../../../cob400_compiler/tests/record_programs/scanrec.json");
fn config() -> Config {
    Config::decode(CONFIG).unwrap()
}
#[test]
fn exact_native_contract_and_explicit_caller() {
    let p = Program::compile(SOURCE, config()).unwrap();
    assert_eq!(p.length(), 25);
    assert_eq!(p.entry(), "SCANREC");
    assert!(!p.generated_source().to_uppercase().contains("FILE SECTION"));
    assert!(
        p.generated_source()
            .contains("PROCEDURE DIVISION USING L400-CONTEXT")
    );
    assert!(p.c_source().contains("memcmp"));
}
#[test]
fn unsupported_source_never_falls_back_to_disk() {
    for (a, b) in [
        ("open input", "open output"),
        (
            "read ORDERS next record end-read",
            "read ORDERS into ROW end-read",
        ),
        ("ASSIGN TO", "ASSIGN TO"),
    ] {
        let s = if a == b {
            SOURCE.replace("\"ORDERS\"", "\"/tmp/personal\"")
        } else {
            SOURCE.replace(a, b)
        };
        assert!(Program::compile(&s, config()).is_err(), "{a}");
    }
    for s in [
        "copy X.",
        "exec sql commit end-exec",
        "01 BAD redefines ROW pic X.",
        ">>source format fixed",
    ] {
        assert!(Program::compile(&(SOURCE.to_string() + s), config()).is_err());
    }
}
#[test]
fn exact_decimal_and_null_copyout_is_atomic() {
    let p = Program::compile(SOURCE, config()).unwrap();
    let old = b"00001+900719925474099203+";
    let row = BTreeMap::from([
        ("ORDNO".into(), Some("1".into())),
        ("AMOUNT".into(), Some("9007199254740992.03".into())),
    ]);
    let (bytes, flags) = p.encode(&row, old).unwrap();
    assert_eq!(&bytes, old);
    assert_eq!(&flags, b"0000+");
    let v = p.decode(&bytes, &flags).unwrap();
    assert_eq!(v["AMOUNT"].as_deref(), Some("9007199254740992.03"));
    let mut row = row;
    row.insert("AMOUNT".into(), None);
    let (bytes, flags) = p.encode(&row, old).unwrap();
    assert_eq!(bytes, old);
    assert_eq!(&flags, b"0001-");
    assert_eq!(p.decode(&bytes, &flags).unwrap()["AMOUNT"], None);
    row.insert("AMOUNT".into(), Some("1.005".into()));
    assert!(p.encode(&row, old).is_err());
    assert_eq!(old, b"00001+900719925474099203+");
    assert!(p.decode(old, b"0002+").is_err());
}
#[test]
fn mismatched_layout_or_nullable_key_rejected() {
    let mut c = config();
    c.key = "AMOUNT".into();
    assert!(Program::compile(SOURCE, c).is_err());
    let mut c = config();
    c.definition = c.definition.replace("18S 2", "17S 2");
    assert!(Program::compile(SOURCE, c).is_err());
    let mut c = config();
    c.access = "RANDOM".into();
    assert!(Program::compile(SOURCE, c).is_err());
}

#[test]
fn char_records_are_exact_and_stateful_units_are_rejected() {
    let mut c = config();
    c.definition="     A          R LINE\n     A            ORDNO          5S 0   1  1\n     A            NOTE           4A     1  8\n".into();
    c.nulls = BTreeMap::from([("NOTE".into(), "ANULL".into())]);
    let head = SOURCE.split("procedure division.").next().unwrap().replace(
        "05 AMOUNT pic S9(16)V9(2) sign trailing separate.",
        "05 NOTE pic X(4).",
    );
    let source = head
        + "procedure division.\n move 0 to ANULL\n open input ORDERS\n read ORDERS next record end-read\n close ORDERS\n goback.\nend program SCANREC.\n";
    let p = Program::compile(&source, c.clone()).unwrap();
    let old = b"00001+KEEP";
    let mut row = BTreeMap::from([
        ("ORDNO".into(), Some("2".into())),
        ("NOTE".into(), Some("HI".into())),
    ]);
    let (bytes, flags) = p.encode(&row, old).unwrap();
    assert_eq!(&bytes, b"00002+HI  ");
    assert_eq!(
        p.decode(&bytes, &flags).unwrap()["NOTE"].as_deref(),
        Some("HI")
    );
    row.insert("NOTE".into(), Some("LONGER".into()));
    assert!(p.encode(&row, old).is_err());
    row.insert("NOTE".into(), Some("ñ".into()));
    assert!(p.encode(&row, old).is_err());
    row.insert("NOTE".into(), None);
    let (bytes, flags) = p.encode(&row, old).unwrap();
    assert_eq!(&bytes[6..], b"KEEP");
    assert_eq!(&flags, b"0001-");
    assert!(Program::compile(&source.replace(" is initial program", ""), c).is_err());
}
