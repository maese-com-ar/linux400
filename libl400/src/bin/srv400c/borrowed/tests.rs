use super::*;
#[test]
fn missing_or_partial_tools_and_installation_options_are_rejected_by_cli() {
    let base = [
        "borrowed", "compile", "--input", "s", "--config", "c", "--output", "o",
    ];
    for extra in [
        vec!["--rustc", "rustc"],
        vec!["--frontend-rlib", "f"],
        vec!["--activate"],
        vec!["--emit", "elf"],
        vec!["--emit", "package", "--emit", "image"],
        vec!["--language", "c"],
    ] {
        assert!(Cli::try_parse_from(base.into_iter().chain(extra)).is_err());
    }
    assert!(Cli::try_parse_from(base).is_ok());
    assert!(Cli::try_parse_from(["borrowed", "inspect", "--input", "a", "--output", "b"]).is_err());
    assert!(
        Cli::try_parse_from([
            "borrowed",
            "check-config",
            "--config",
            "a",
            "--cobc",
            "cobc"
        ])
        .is_err()
    );
}

/// This explicit fixture preparation writes only reviewed source/config/header
/// data. The Python consumer separately invokes the actual artifact-only CLI.
#[test]
#[ignore = "Explicit own CLI fixture preparation; requires a fresh private destination"]
fn prepare_own_borrowed_cli_sources() {
    use l400::compiler::service::{
        CobolBindings, CobolExport,
        borrowed::{
            self,
            tool::{CPlan, Config, Construction},
        },
    };
    use l400::service::activation::binder::{Export, Mode, Parameter, Scalar, imports};
    let root = PathBuf::from(std::env::var_os("L400_BORROWED_CLI_FIXTURES").unwrap());
    assert!(!root.exists());
    fs::create_dir(&root).unwrap();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let base = repo.join("src/service/activation/binder");
    let profile = imports::Profile {
        profile_version: 1,
        context: imports::CONTEXT.into(),
        imports: vec![],
    };
    let e = |name: &str, symbol: &str, parameters: Vec<Parameter>, result: Scalar| Export {
        name: name.into(),
        native_symbol: symbol.into(),
        semantic_version: 1,
        parameters,
        result: Some(result),
        context: imports::CONTEXT.into(),
    };
    let param = |name: &str, mode: Mode, scalar: Scalar| Parameter {
        name: name.into(),
        mode,
        scalar,
    };
    let post = e(
        "POST",
        "own_post_v2",
        vec![
            param("DELTA", Mode::Value, Scalar::Int16),
            param("NOTE", Mode::CopyInOut, Scalar::Character { length: 8 }),
            param("COUNT", Mode::CopyOut, Scalar::Int16),
        ],
        Scalar::Int16,
    );
    let counter = e("COUNT", "own_count_v2", vec![], Scalar::Int16);
    let c = imports::descriptor(
        "OWNLEAF".into(),
        "own-borrowed-cli1".into(),
        vec![post.clone(), counter.clone()],
    );
    for (name, text) in [
        ("post.h", post.c_borrowed_header("post").unwrap()),
        ("counter.h", counter.c_borrowed_header("counter").unwrap()),
    ] {
        fs::write(root.join(name), text).unwrap();
    }
    fs::copy(
        base.join("image/borrowed/common.inc"),
        root.join("common.inc"),
    )
    .unwrap();
    fs::copy(base.join("image/borrowed/leaf.c"), root.join("c.source")).unwrap();
    let c = Config {
        config_version: 1,
        construction: Construction::C(CPlan {
            descriptor: c,
            profile: profile.clone(),
            state: service::image::Plan {
                state_bytes: 8,
                state_alignment: 4,
            },
        }),
    };
    fs::write(root.join("c.json"), serde_json::to_vec_pretty(&c).unwrap()).unwrap();
    let post = e(
        "POST",
        "borrowed_cob_post_v1",
        vec![
            param(
                "DELTA",
                Mode::Value,
                Scalar::Decimal {
                    precision: 31,
                    scale: 2,
                },
            ),
            param("NOTE", Mode::CopyInOut, Scalar::Character { length: 8 }),
            param("COUNT", Mode::CopyOut, Scalar::Int16),
            param("LOCAL", Mode::CopyOut, Scalar::Int16),
        ],
        Scalar::Decimal {
            precision: 31,
            scale: 2,
        },
    );
    let read = e(
        "READ",
        "borrowed_cob_read_v1",
        vec![],
        Scalar::Decimal {
            precision: 31,
            scale: 2,
        },
    );
    let field = |name: &str, width: u32, scale: u32, row: usize| {
        let mut b = vec![b' '; 44];
        b[5] = b'A';
        b[18..18 + name.len()].copy_from_slice(name.as_bytes());
        b[29..34].copy_from_slice(format!("{width:>5}").as_bytes());
        b[34] = b'S';
        b[35..37].copy_from_slice(format!("{scale:>2}").as_bytes());
        b[37] = b'O';
        b[38..41].copy_from_slice(format!("{row:>3}").as_bytes());
        b[41..44].copy_from_slice(b"  1");
        String::from_utf8(b).unwrap() + "\n"
    };
    let cob = Config {
        config_version: 1,
        construction: Construction::Cobol(borrowed::cobol::CobolPlan {
            descriptor: imports::descriptor(
                "COBIMAGELEAF".into(),
                "own-borrowed-cobol-images1".into(),
                vec![post, read],
            ),
            profile: profile.clone(),
            bindings: CobolBindings {
                state_source: "     A          R STATE\n".to_owned()
                    + &field("COUNT", 5, 0, 1)
                    + &field("TOTAL", 31, 2, 2),
                state_format: "STATE".into(),
                state_prefix: "SSTATE".into(),
                initial: [
                    ("COUNT".into(), "0".into()),
                    ("TOTAL".into(), "9007199254740992.03".into()),
                ]
                .into(),
                exports: vec![
                    CobolExport {
                        name: "POST".into(),
                        prefix: "BPST".into(),
                        module: "BORROWPOST".into(),
                    },
                    CobolExport {
                        name: "READ".into(),
                        prefix: "BRD".into(),
                        module: "COBLEAFRD".into(),
                    },
                ],
            },
            imports: vec![],
        }),
    };
    fs::write(
        root.join("cobol.json"),
        serde_json::to_vec_pretty(&cob).unwrap(),
    )
    .unwrap();
    let body = fs::read_to_string(base.join("cobol/borrowed/fixture/post.cob")).unwrap();
    let read = fs::read_to_string(base.join("cobol/borrowed/fixture/read.cob"))
        .unwrap()
        .replace("BORROWREAD", "COBLEAFRD");
    fs::write(root.join("cobol.source"), format!("{body}\n{read}")).unwrap();
    // The native source contract is explicit, independent of SQL/DDS or installed jobs.
    let rpg = "**free\ndcl-s Count int(5) inz(0);\ndcl-proc Countup;\ndcl-pi *n int(5);end-pi;\nCount += 1;return Count;end-proc;\n";
    let p = borrowed::native::Plan {
        descriptor: imports::descriptor(
            "OWNNATIVECLI".into(),
            "own-borrowed-cli1".into(),
            vec![e("COUNTUP", "own_cli_count_v1", vec![], Scalar::Int16)],
        ),
        profile,
    };
    fs::write(root.join("rpg.source"), rpg).unwrap();
    fs::write(
        root.join("rpg.json"),
        serde_json::to_vec_pretty(&Config {
            config_version: 1,
            construction: Construction::Rpg(p.clone()),
        })
        .unwrap(),
    )
    .unwrap();
    let program = l400_rpg_frontend::service_producer::BorrowedProgram::compile(rpg).unwrap();
    let signatures = program.signatures(&["COUNTUP"]).unwrap();
    let rust = r#"use l400_rpg_frontend::{Diagnostic,native::{Site,Kind,service::{BorrowedService,BorrowedContext,Signature,Transfer}}};
pub struct Service{count:i16}
impl BorrowedService for Service{
fn create()->Result<Self,Diagnostic>{Ok(Self{count:0})}
fn signatures()->Vec<Signature>{vec![Signature{name:"COUNTUP".into(),parameters:vec![],result:Some(Kind::Integer16)}]}
fn imports()->Vec<Signature>{vec![]}
fn invoke_shared(&mut self,_:&Signature,_:&[&str],c:&mut dyn BorrowedContext)->Result<Transfer,Diagnostic>{c.step(Site{line:1,column:1})?;self.count+=1;Ok(Transfer{values:vec![],result:Some(self.count.to_string())})}}
"#;
    fs::write(root.join("rust.source"), rust).unwrap();
    fs::write(
        root.join("rust.json"),
        serde_json::to_vec_pretty(&Config {
            config_version: 1,
            construction: Construction::Rust(borrowed::native::RustPlan {
                plan: p,
                tables: borrowed::native::Tables::from_signatures(&signatures, &[]),
            }),
        })
        .unwrap(),
    )
    .unwrap();
}
