//! Decoder/render consumer only: no RuntimeSession connection or socket fixture.
use super::*;
use ratatui::{Terminal, backend::TestBackend};
#[test]
fn actual_service_responses_accept_distinct_libraries_and_render_in_process() {
    let data = if let Ok(dir) = std::env::var("L400_REGISTRY_EVIDENCE_DIR") {
        std::fs::read(std::path::Path::new(&dir).join("qualified-service-responses.json")).unwrap()
    } else {
        include_bytes!("qualified-service-responses.json").to_vec()
    };
    let responses: Vec<l400::service::Response> = serde_json::from_slice(&data).unwrap();
    let list = rows(&responses[0].tables[0], SBS).unwrap();
    assert_eq!(list.len(), 3);
    assert_ne!(list[0][0], list[1][0]);
    let detail = rows(&responses[1].tables[0], SBS).unwrap();
    let fields = [
        ("SBS".into(), "APPA/SBS".into()),
        ("OBJID".into(), "id-APPA-SBS".into()),
    ]
    .into();
    let queues = detail_queues(&detail, &responses[1].tables[1], &fields).unwrap();
    let mut mismatched = responses[1].tables[1].clone();
    mismatched.rows[0][4] = Some("APPB/SBS".into());
    assert!(detail_queues(&detail, &mismatched, &fields).is_err());
    assert!(
        detail_queues(
            &detail,
            &responses[1].tables[1],
            &[
                ("SBS".into(), "APPA/SBS".into()),
                ("OBJID".into(), "stale".into())
            ]
            .into()
        )
        .is_err()
    );
    assert_eq!(detail[0][0], "APPA/SBS");
    assert_eq!(&detail[0][2..4], ["ACTIVE", "3"]);
    assert_eq!(&queues[0][2..4], ["RELEASED", "4"]);
    assert_eq!(queues[0][4], detail[0][0]);
    assert_eq!(queues[0][5], detail[0][1]);
    let mut table = SubfileTable::new(
        vec!["Subsystem", "State", "Max", "Visible queues"],
        vec![22, 12, 8, 18],
    );
    table.set_rows(
        list.iter()
            .map(|r| vec![r[0].clone(), r[2].clone(), r[3].clone(), r[4].clone()])
            .collect(),
    );
    // Test-only SessionContext construction does no I/O; render never uses it.
    let mut view = BatchRegistry {
        session: SessionContext::new(7),
        command: "L400WRKSBS".into(),
        rows: list,
        table,
        detail: None,
        lines: vec![],
        scroll: 0,
        status: String::new(),
        help: false,
    };
    for (width, height) in [(80, 24), (132, 27)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| view.render(f)).unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(
            text.contains("APPA/SBS") && text.contains("APPB/SBS") && text.contains("QSYS/SBS")
        );
    }
}
#[test]
fn decoder_rejects_unqualified_temporary_alias_and_duplicate_ids() {
    let row = ["APPA/SBS", "one-id", "ACTIVE", "2", "0"];
    let mut table = ResultTable {
        columns: SBS.iter().map(|s| (*s).into()).collect(),
        rows: vec![row.iter().map(|s| Some((*s).into())).collect()],
    };
    assert!(rows(&table, SBS).is_ok());
    for name in ["SBS", "QTEMP/SBS", "APPA/../SBS", "APPA/SBS/X"] {
        table.rows[0][0] = Some(name.into());
        assert!(rows(&table, SBS).is_err());
    }
    table.rows[0][0] = Some("APPA/SBS".into());
    let mut other = table.rows[0].clone();
    other[0] = Some("APPB/SBS".into());
    table.rows.push(other);
    assert!(rows(&table, SBS).is_err());
}
