//! Compile the existing pure installed diagnostic parser, not its runtime/service.
//! These schema/hash adapters have no object, spool, history or authority operations.
use crossterm::event::{KeyCode, KeyEvent};
use l400_rpg_frontend::{Diagnostic, Program};
use l400_source_tools::{Action, RpgReferences};

mod service {
    #[derive(Debug)]
    pub struct ResultTable {
        pub columns: Vec<String>,
        pub rows: Vec<Vec<Option<String>>>,
    }
}
mod spool {
    pub fn digest(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }
}
#[path = "../../libl400/src/compiler/diagnostics.rs"]
mod installed_parser;

#[test]
fn driver_observations_match_the_actual_installed_parser_and_current_buffer_view() {
    let column = "00001  dcl-s N int(5);\n00002C                   EVAL      N=\n";
    for (source, profile) in [("**free\ndcl-s N int(5);\nN=;\n", '1'), (column, '2')] {
        let diagnostic = if profile == '1' {
            Program::compile(source)
        } else {
            Program::compile_fixed(source)
        }
        .unwrap_err();
        let alias = "explicit source path.rpgle";
        let report = diagnostic.compiler_output(alias).unwrap();
        let sources = [installed_parser::Source {
            alias,
            reference: "LOCAL/DECLARED(MEMBER)",
            file_id: "caller-label",
            content: source,
        }];
        let parsed = installed_parser::parse("rpgle", &report, &sources);
        assert_eq!(parsed.len(), 1);
        assert_eq!(
            (parsed[0].line, parsed[0].column),
            (diagnostic.line, Some(diagnostic.column))
        );
        assert_eq!(
            parsed[0].source_sha256,
            l400_source_tools::build::Revision::of(source.as_bytes()).hex()
        );
        assert_eq!(
            installed_parser::from_table(&installed_parser::table(&parsed)),
            Some(parsed)
        );
        assert!(
            installed_parser::parse(
                "rpgle",
                &report.replace(alias, "not-declared.rpgle"),
                &sources
            )
            .is_empty()
        );
        let current = source.split('\n').map(str::to_string).collect::<Vec<_>>();
        let mut view = RpgReferences::new(&current, "RPGLE").unwrap();
        view.handle(KeyEvent::from(KeyCode::Char(profile)), &current);
        assert_eq!(
            view.handle(KeyEvent::from(KeyCode::Enter), &current),
            Action::Locate {
                row: diagnostic.line - 1,
                column: diagnostic.column - 1
            }
        );
    }
}
#[test]
fn bounded_observations_roundtrip_the_installed_seven_column_contract() {
    let source = "x\n";
    let d = Diagnostic {
        line: 1,
        column: 1,
        message: "é\t\n".repeat(4096),
    };
    let output = d.compiler_output("source").unwrap();
    let sources = [installed_parser::Source {
        alias: "source",
        reference: "label",
        file_id: "id",
        content: source,
    }];
    let parsed = installed_parser::parse("rpgle", &output, &sources);
    assert_eq!(parsed.len(), 1);
    assert!(parsed[0].message.len() <= installed_parser::MAX_MESSAGE);
    let table = installed_parser::table(&parsed);
    assert_eq!(
        table.columns,
        [
            "SOURCE",
            "FILE_ID",
            "SOURCE_SHA256",
            "LINE",
            "COLUMN",
            "LEVEL",
            "MESSAGE"
        ]
    );
    assert_eq!(installed_parser::from_table(&table), Some(parsed));
}
