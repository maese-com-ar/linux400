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
fn keyed_read_decodes_only_its_nonnullable_key_at_the_declared_offset() {
    let p = Program::compile(SOURCE, config()).unwrap();
    let mut bytes = vec![0xff; p.length()];
    bytes[..6].copy_from_slice(b"00002+");
    assert_eq!(
        p.decode_key(&bytes).unwrap(),
        BTreeMap::from([("ORDNO".into(), Some("2".into()))])
    );
    assert!(p.decode(&bytes, b"0000+").is_err());
    assert!(p.decode(&bytes, b"0002+").is_err());
    assert!(p.decode_key(&bytes[..bytes.len() - 1]).is_err());
    bytes[0] = b'?';
    assert!(p.decode_key(&bytes).is_err());

    // The key need not be the first FD field. Skip invalid preceding storage
    // while retaining exact decimal validation of the selected field.
    let mut c = config();
    c.key = "AMOUNT".into();
    c.nulls.clear();
    let p = Program::compile(
        &SOURCE.replace("record key is ORDNO", "record key is AMOUNT"),
        c,
    )
    .unwrap();
    let mut bytes = vec![0xff; p.length()];
    bytes[6..].copy_from_slice(b"900719925474099203+");
    assert_eq!(
        p.decode_key(&bytes).unwrap(),
        BTreeMap::from([("AMOUNT".into(), Some("9007199254740992.03".into()))])
    );
    bytes[6] = b'?';
    assert!(p.decode_key(&bytes).is_err());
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
    let mut char_key_config = c.clone();
    char_key_config.key = "NOTE".into();
    char_key_config.nulls.clear();
    let char_key = Program::compile(
        &source.replace("record key is ORDNO", "record key is NOTE"),
        char_key_config,
    )
    .unwrap();
    let mut key_bytes = vec![0xff; char_key.length()];
    key_bytes[6..].copy_from_slice(b"HI  ");
    assert_eq!(
        char_key.decode_key(&key_bytes).unwrap(),
        BTreeMap::from([("NOTE".into(), Some("HI".into()))])
    );
    for invalid in [b'\n', 0x80] {
        key_bytes[6] = invalid;
        assert!(char_key.decode_key(&key_bytes).is_err());
    }
    assert!(Program::compile(&source.replace(" is initial program", ""), c).is_err());
}

#[test]
fn two_combined_sources_have_one_explicit_context_and_reuse_sql_plans() {
    for (source, config) in [
        (
            include_str!("../../../cob400_compiler/tests/record_programs/scansql.cob"),
            include_bytes!("../../../cob400_compiler/tests/record_programs/scansql.json")
                .as_slice(),
        ),
        (
            include_str!("../../../cob400_compiler/tests/record_programs/editsql.cob"),
            include_bytes!("../../../cob400_compiler/tests/record_programs/editsql.json")
                .as_slice(),
        ),
    ] {
        let p = Program::compile(source, Config::decode(config).unwrap()).unwrap();
        assert_eq!(p.abi_version(), 2);
        assert!(p.sql().unwrap().sql_program().instructions().len() > 5);
        let code = p.generated_source();
        assert_eq!(
            code.matches("PROCEDURE DIVISION USING L400-CONTEXT")
                .count(),
            1
        );
        assert_eq!(code.matches("LINKAGE SECTION").count(), 1);
        assert!(!code.contains("EXEC SQL"));
        assert!(code.contains("PERFORM SQ"));
        assert!(p.c_source().contains("c->sql(c->data,index,record,len)"));
        let mut legacy = p.config().clone();
        legacy.version = "COBREC1".into();
        assert!(Program::compile(source, legacy).is_err());
    }
}

#[test]
fn combined_declare_section_may_precede_file_status_without_overlapping_edits() {
    let source = include_str!("../../../cob400_compiler/tests/record_programs/editsql.cob");
    let declarations = "01 FS pic XX.\n01 ANULL pic S9(4) sign trailing separate.\n";
    let moved = source.replace(declarations, "").replace(
        "exec sql end declare section end-exec.",
        &format!("exec sql end declare section end-exec.\n{declarations}"),
    );
    let c = Config::decode(include_bytes!(
        "../../../cob400_compiler/tests/record_programs/editsql.json"
    ))
    .unwrap();
    let p = Program::compile(&moved, c).unwrap();
    assert_eq!(p.generated_source().matches("01 FS pic XX.").count(), 1);
    assert!(!p.generated_source().contains("EXEC SQL"));
}
