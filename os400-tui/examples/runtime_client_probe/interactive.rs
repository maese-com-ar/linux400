use super::*;
use os400_tui::screens::{interactive_jobs::Jobs, main_menu::MainMenu};

pub(super) fn review(session: &SessionContext) {
    let id = session.snapshot().runtime_job_id.unwrap();
    for (w, h) in [(80, 24), (132, 27)] {
        let draw = |screen: &mut dyn Screen| {
            let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
            t.draw(|frame| screen.render(frame)).unwrap();
            t.backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect::<String>()
        };
        let mut menu = MainMenu::command_menu("USER", session.clone());
        key(&mut menu, KeyCode::Char('5'));
        let result = menu.handle_key(KeyCode::Enter.into());
        assert_eq!(result.next, Some(ScreenId::InteractiveJobs));
        let mut batch = WorkManagement::with_command(Some("WRKACTJOB"), session.clone());
        assert!(draw(&mut batch).contains("F9=Interactive jobs"));
        assert_eq!(
            batch.handle_key(KeyCode::F(9).into()).next,
            Some(ScreenId::InteractiveJobs)
        );
        let mut list = Jobs::new(
            session.clone(),
            "WRKACTJOB TYPE(*INTERACT) USER(*CURRENT) SEQ(*STATUS)",
        );
        key(&mut list, KeyCode::F(5));
        let rendered = draw(&mut list);
        for part in [
            "Work with Interactive Jobs",
            "10=Job log",
            "WAIT",
            "QPADEV",
            "WRKACTJOB",
            "ACTIVE",
        ] {
            assert!(rendered.contains(part), "{rendered}");
        }
        key(&mut list, KeyCode::Char('5'));
        let detail = list.handle_key(KeyCode::Enter.into());
        assert_eq!(detail.next, Some(ScreenId::InteractiveJobs));
        let args = detail.data.unwrap();
        assert!(args.contains(&format!("SESSION('{id}')")));
        let mut job = Jobs::new(session.clone(), &args);
        let text = draw(&mut job);
        assert!(
            text.contains("Display Interactive Job")
                && text.contains(&id)
                && text.contains("WRKJOB"),
            "{text}"
        );
        let log = job.handle_key(KeyCode::F(10).into());
        assert_eq!(log.next, Some(ScreenId::InteractiveJobs));
        key(&mut list, KeyCode::Char('1'));
        key(&mut list, KeyCode::Char('0'));
        assert_eq!(list.handle_key(KeyCode::Enter.into()).data, log.data);
        let mut history = Jobs::new(session.clone(), &format!("{} MAXENT(2)", log.data.unwrap()));
        let initial = draw(&mut history);
        for needle in ["Interactive Job Log", "SESSION", "*INFO", "F8=More"] {
            assert!(initial.contains(needle), "{initial}");
        }
        let mut pages = 0;
        while draw(&mut history).contains("F8=More") {
            key(&mut history, KeyCode::F(8));
            pages += 1;
            assert!(pages < 128, "Own history reader failed to converge");
        }
        assert!(pages > 0 && draw(&mut history).contains("F7=Previous"));
        key(&mut history, KeyCode::F(7));
        assert!(draw(&mut history).contains("F8=More"));
        key(&mut history, KeyCode::F(5));
        assert!(draw(&mut history).contains("SESSION"));
        assert_eq!(session.snapshot().runtime_job_id.as_ref(), Some(&id));
        println!(
            "PASS {w}x{h} live jobs, current detail, session-bound log, finite review, refresh"
        );
    }
}
