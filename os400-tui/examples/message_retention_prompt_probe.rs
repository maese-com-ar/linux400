//! Actual F6 read-only plan identity, explicit policy and paged metadata.
use crossterm::event::{KeyCode, KeyEvent};
use os400_tui::{
    SessionContext,
    screens::{Screen, ScreenId, cmd_line::CommandLine, message_queue::MessageQueue},
};
use ratatui::{Terminal, backend::TestBackend};
use std::collections::{BTreeMap, BTreeSet};
fn render(screen: &mut dyn Screen, width: u16) -> Vec<String> {
    let mut terminal =
        Terminal::new(TestBackend::new(width, if width == 80 { 24 } else { 27 })).unwrap();
    terminal.draw(|frame| screen.render(frame)).unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .chunks(usize::from(width))
        .map(|row| row.iter().map(|cell| cell.symbol()).collect())
        .collect()
}
fn key(screen: &mut dyn Screen, code: KeyCode) -> os400_tui::screens::ScreenResult {
    screen.handle_key(KeyEvent::from(code))
}
fn fields(command: &str) -> BTreeMap<String, String> {
    let tokens = l400::cl::tokenize(command).unwrap();
    l400::cl::parse_fields(&tokens[1..].join(" ")).unwrap()
}
fn pages(screen: &mut dyn Screen, width: u16) -> (BTreeSet<u64>, String) {
    let mut numbers = BTreeSet::new();
    let mut text = String::new();
    for _ in 0..16 {
        for line in render(screen, width) {
            if let Ok(number) = line.trim().parse::<u64>() {
                numbers.insert(number);
            }
            text.push_str(&line);
            text.push('\n');
        }
        key(screen, KeyCode::PageDown);
    }
    for _ in 0..16 {
        key(screen, KeyCode::PageUp);
    }
    (numbers, text)
}
fn main() {
    let mut args = std::env::args().skip(1);
    let endpoint = args.next().unwrap();
    let expected = args
        .next()
        .unwrap()
        .split(',')
        .map(|n| n.parse::<u64>().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(expected.len(), 64);
    let identity = args.next().unwrap();
    let dead = args.next().as_deref() == Some("--dead");
    assert!(std::env::var_os("L400_RUNTIME_SOCKET").is_none());
    let session = SessionContext::with_runtime(std::process::id() as u64, endpoint.into());
    let query = format!(
        "DSPMSG MSGQ(QGPL/RETQ) MSGKEY({}) MSGTYPE(*INFO) ATTENDED(*YES) SEV(99)",
        expected.first().unwrap()
    );
    let mut checks = vec![];
    if dead {
        assert!(session.execute_runtime("SESSION", &[]).is_err());
        let mut view = MessageQueue::new(Some(&query), session);
        assert!(key(&mut view, KeyCode::F(6)).next.is_none());
        let text = render(&mut view, 132).join("\n");
        assert!(
            !text.contains("FAKE_LOCAL_RETENTION_BODY") && !text.contains("retention-private"),
            "{text}"
        );
        checks.push("dead bound endpoint rejects F6 identity lookup without local canary fallback");
    } else {
        session.execute_runtime("SESSION", &[]).unwrap();
        let job = session.snapshot().runtime_job_id;
        let mut view = MessageQueue::new(Some(&query), session.clone());
        let prompt = key(&mut view, KeyCode::F(6));
        assert_eq!(prompt.next, Some(ScreenId::CommandPrompt));
        let seeded = fields(prompt.data.as_deref().unwrap());
        assert_eq!(seeded.len(), 3);
        assert_eq!(seeded["MSGQ"], "QGPL/RETQ");
        assert_eq!(seeded["OP"], "*PLAN");
        assert_eq!(seeded["OBJID"], identity);
        checks.push("F6 captures current queue identity and seeds exactly queue PLAN identity without display filters");
        let mut form = CommandLine::with_command(session.clone(), prompt.data.as_deref(), true);
        key(&mut form, KeyCode::F(10));
        key(&mut form, KeyCode::F(11));
        for width in [80, 132] {
            let text = render(&mut form, width).join("\n");
            assert!(text.contains("KEEP") && text.contains(&identity), "{text}");
        }
        assert!(key(&mut form, KeyCode::Enter).next.is_none());
        let required = render(&mut form, 80).join("\n");
        assert!(
            required.contains("KEEP") && required.contains("required"),
            "{required}"
        );
        checks.push("shared form80/132 requires explicit KEEP before requesting a plan");
        // The validation error moves focus directly to the missing KEEP value.
        key(&mut form, KeyCode::Char('0'));
        assert!(key(&mut form, KeyCode::Enter).next.is_none());
        let result = session
            .execute_runtime(
                "L400RTNMSG",
                &[
                    "MSGQ(QGPL/RETQ)".into(),
                    "OP(*PLAN)".into(),
                    "KEEP(0)".into(),
                    format!("OBJID({identity})"),
                ],
            )
            .unwrap();
        let table = &result.tables[0];
        let get = |name: &str| {
            table.rows[0][table.columns.iter().position(|n| n == name).unwrap()]
                .as_deref()
                .unwrap()
        };
        let digest = get("PLAN").to_string();
        assert_eq!(get("REMOVE_COUNT"), "64");
        assert_eq!(get("ATTENDED"), "64");
        assert_eq!(get("STATE"), "PLANNED");
        checks.push(
            "explicit KEEP0 plans the entire64-message queue despite one-message display selection",
        );
        let mut all_text = String::new();
        for width in [80, 132] {
            let (numbers, text) = pages(&mut form, width);
            assert_eq!(numbers, expected, "{text}");
            for fragment in [
                "State: PLANNED",
                "KEEP: 0",
                "Remove count: 64",
                "Retired available: 4096",
                digest.as_str(),
            ] {
                assert!(text.contains(fragment), "{fragment}: {text}");
            }
            assert!(!text.contains("retention-private"));
            all_text.push_str(&text);
            checks.push(if width == 80 {
                "paged80 shows full hash capacity and all64 selected numbers"
            } else {
                "paged132 shows the same complete metadata and all64 selected numbers"
            });
        }
        key(&mut form, KeyCode::F(4));
        key(&mut form, KeyCode::F(11));
        let reopened = render(&mut form, 132).join("\n");
        assert!(
            reopened.contains(&identity) && reopened.contains("KEEP"),
            "{reopened}"
        );
        assert!(key(&mut form, KeyCode::Enter).next.is_none());
        assert!(render(&mut form, 80).join("\n").contains("State: PLANNED"));
        checks.push("F4 reopens exact reviewed KEEP and identity without adding apply fields");
        key(&mut form, KeyCode::F(4));
        for _ in 0..3 {
            key(&mut form, KeyCode::Tab);
        }
        for character in u64::MAX.to_string().chars() {
            key(&mut form, KeyCode::Char(character));
        }
        assert!(key(&mut form, KeyCode::Enter).next.is_none());
        let (numbers, timed) = pages(&mut form, 80);
        assert_eq!(numbers, expected);
        assert!(
            timed.contains(&format!("Before ACK ms (exclusive): {}", u64::MAX))
                && timed.contains("Unknown ACK times protected: 0"),
            "{timed}"
        );
        checks.push(
            "explicit maximum ACK cutoff preserves complete timed plan metadata without adoption",
        );
        assert_eq!(session.snapshot().runtime_job_id, job);
        assert!(!all_text.contains("retention-private") && !timed.contains("retention-private"));
        checks.push("all plan reads retain authenticated runtime job and expose no message body");
    }
    println!(
        "{}",
        serde_json::json!({"result":"PASS","checks":checks,"actual_uid":unsafe{libc::getuid()}})
    );
}
