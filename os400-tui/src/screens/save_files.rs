//! Operator inventory. Selection opens a command prompt and supplies only
//! a checked local name. The receipt, target and confirmation stay independent.
use super::{Screen, ScreenId, ScreenResult, classic};
use crate::{
    session::SessionContext,
    style::STYLE_NORMAL,
    widgets::{
        help_bar::{CpfMessage, HelpAction, HelpBar},
        subfile_table::SubfileTable,
    },
};
use crossterm::event::{KeyCode, KeyEvent};
use l400::service::ResultTable;
use ratatui::{
    Frame,
    layout::{Constraint, Layout},
};

const INVALID: &str = "CPF9898 Inconsistent save inventory. Refresh with F5.";
const PAGE: usize = 128;

struct Listing {
    rows: Vec<Vec<String>>,
    next: Option<String>,
}

fn valid_stamp(value: &str) -> bool {
    value.len() == 19
        && value.bytes().enumerate().all(|(i, c)| match i {
            4 | 7 => c == b'-',
            10 => c == b' ',
            13 | 16 => c == b':',
            _ => c.is_ascii_digit(),
        })
}

fn decode(tables: &[ResultTable], after: &str) -> Result<Listing, String> {
    let Some((table, rest)) = tables.split_first() else {
        return Err(INVALID.into());
    };
    if table.columns != ["SAVF", "MODIFIED_UTC", "BYTES", "STATUS"] || table.rows.len() > PAGE {
        return Err(INVALID.into());
    }
    let mut previous = after;
    let mut rows = Vec::new();
    for row in &table.rows {
        let [Some(name), modified, size, Some(status)] = row.as_slice() else {
            return Err(INVALID.into());
        };
        if name.as_str() <= previous
            || name.len() > 10
            || !name.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
            || !name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            return Err(INVALID.into());
        }
        let (date, bytes) = match (status.as_str(), modified, size) {
            ("UNCHECKED", Some(date), Some(size))
                if valid_stamp(date)
                    && size.parse::<u64>().is_ok_and(|n| {
                        (1..=96 * 1024 * 1024).contains(&n) && n.to_string() == *size
                    }) =>
            {
                (date.clone(), size.clone())
            }
            ("REJECTED", None, None) => (String::new(), String::new()),
            _ => return Err(INVALID.into()),
        };
        rows.push(vec![
            String::new(),
            name.clone(),
            date,
            bytes,
            status.clone(),
        ]);
        previous = name;
    }
    let next = match rest {
        [] => None,
        [cursor]
            if rows.len() == PAGE
                && cursor.columns == ["AFTER"]
                && cursor.rows == [vec![Some(previous.to_owned())]] =>
        {
            Some(previous.to_owned())
        }
        _ => return Err(INVALID.into()),
    };
    Ok(Listing { rows, next })
}

pub struct SaveFiles {
    session: SessionContext,
    table: SubfileTable,
    status: String,
    pages: Vec<String>,
    next: Option<String>,
}

impl SaveFiles {
    pub fn new(session: SessionContext) -> Self {
        let mut view = Self {
            session,
            table: SubfileTable::new(
                vec!["Opt", "Save file", "Modified UTC", "Bytes", "Status"],
                vec![3, 10, 19, 12, 12],
            ),
            status: String::new(),
            pages: Vec::new(),
            next: None,
        };
        view.refresh();
        view
    }

    fn refresh(&mut self) {
        let after = self.pages.last().map(String::as_str).unwrap_or("");
        let args = if after.is_empty() {
            vec![]
        } else {
            vec![format!("AFTER({after})")]
        };
        let result = self
            .session
            .execute_runtime("WRKSAVF", &args)
            .and_then(|response| {
                if !response.succeeded() {
                    return Err(format!("{} {}", response.code, response.message));
                }
                decode(&response.tables, after)
            });
        self.update(result);
    }

    fn update(&mut self, result: Result<Listing, String>) {
        self.table.set_rows(Vec::new());
        self.next = None;
        match result {
            Err(message) => self.status = message,
            Ok(listing) => {
                self.table.set_rows(listing.rows);
                self.next = listing.next;
                self.status = if self.table.is_empty() {
                    "No matching save files.".into()
                } else if self.next.is_some() {
                    "More files available. F8 loads the next set.".into()
                } else {
                    "Use the original SHA256 receipt to verify a save file.".into()
                };
            }
        }
    }

    fn prompt(&mut self, command: &str) -> ScreenResult {
        match self.table.selected_row() {
            Some(row) if row[4] == "UNCHECKED" => ScreenResult::with_data(
                ScreenId::CommandPrompt,
                format!("{command} SAVF({})", row[1]),
            ),
            _ => {
                self.status = "CPF0006 Select an unchecked private save file.".into();
                ScreenResult::none()
            }
        }
    }
}

impl Screen for SaveFiles {
    #[cfg(feature = "terminal-5250")]
    fn device_table(&mut self) -> Option<&mut crate::widgets::SubfileTable> {
        Some(&mut self.table)
    }

    fn displayed_status(&self) -> Option<&str> {
        Some(self.status.as_str())
    }

    fn contextual_help(&self) -> Vec<String> {
        [
            "WRKSAVF - Work with Save Files",
            "The inventory shows names, modification times and sizes only.",
            "Use 5 with your original SHA256 receipt before considering a restore.",
            "6 and 7 open prompts. Supply the original target and confirm separately.",
            "A library must be empty and retain its original identity and authority.",
            "Rejected entries have unsafe metadata and cannot be selected.",
            "Page Up and Page Down scroll. F7 and F8 fetch adjacent sets of files.",
            "Refresh after any change. Check a lost reply before trying again.",
        ]
        .into_iter()
        .map(String::from)
        .collect()
    }

    fn render(&mut self, frame: &mut Frame) {
        let area = super::screen_area(frame);
        classic::title(frame, area, "WRKSAVF", "Work with Save Files");
        let [_, table, message, help] = Layout::vertical([
            Constraint::Length(5),
            Constraint::Min(3),
            Constraint::Length(1),
            Constraint::Length(2),
        ])
        .areas(area);
        classic::line(
            frame,
            area,
            2,
            1,
            "Type one option and press Enter. Each option opens a prompt.",
            STYLE_NORMAL,
        );
        classic::line(
            frame,
            area,
            3,
            1,
            "5=Verify   6=Restore object   7=Restore library",
            STYLE_NORMAL,
        );
        self.table.render(frame, table);
        CpfMessage::from_status(self.status.clone()).render(frame, message);
        let mut actions = vec![
            HelpAction::new("F1", "Help"),
            HelpAction::new("F3", "Exit"),
            HelpAction::new("F4", "Verify"),
            HelpAction::new("F5", "Refresh"),
        ];
        if !self.pages.is_empty() {
            actions.push(HelpAction::new("F7", "Previous"));
        }
        if self.next.is_some() {
            actions.push(HelpAction::new("F8", "More"));
        }
        actions.push(HelpAction::new("F12", "Back"));
        HelpBar::new().actions(actions).render(frame, help);
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        let Some(key) = self.table.confirm_option(key) else {
            return ScreenResult::none();
        };
        match key.code {
            KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => return ScreenResult::back(),
            KeyCode::F(5) => self.refresh(),
            KeyCode::F(7) if !self.pages.is_empty() => {
                self.pages.pop();
                self.refresh();
            }
            KeyCode::F(8) if self.next.is_some() => {
                self.pages.push(self.next.take().unwrap());
                self.refresh();
            }
            KeyCode::Up => self.table.select_prev(),
            KeyCode::Down => self.table.select_next(),
            KeyCode::PageUp => self.table.page_up(),
            KeyCode::PageDown => self.table.page_down(),
            KeyCode::Char('5') | KeyCode::F(4) => return self.prompt("DSPSAVF"),
            KeyCode::Char('6') => return self.prompt("RSTOBJ"),
            KeyCode::Char('7') => return self.prompt("RSTLIB"),
            KeyCode::Char(_) | KeyCode::Null => self.status = "CPF0006 Use 5, 6 or 7.".into(),
            _ => {}
        }
        ScreenResult::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    fn table(name: &str) -> ResultTable {
        ResultTable {
            columns: ["SAVF", "MODIFIED_UTC", "BYTES", "STATUS"]
                .map(String::from)
                .into(),
            rows: vec![vec![
                Some(name.into()),
                Some("2026-12-26 01:40:00".into()),
                Some("137".into()),
                Some("UNCHECKED".into()),
            ]],
        }
    }

    #[test]
    fn prompts_never_copy_a_digest_or_confirm_and_failed_refresh_clears_selection() {
        let mut screen = SaveFiles::new(SessionContext::new(47));
        screen.update(decode(&[table("MON1")], ""));
        for (width, height) in [(80, 24), (132, 27)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| screen.render(frame)).unwrap();
            let rendered = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect::<String>();
            for label in [
                "Work with Save Files",
                "5=Verify",
                "MON1",
                "UNCHECKED",
                "F12",
            ] {
                assert!(rendered.contains(label), "{label}");
            }
        }
        for (opt, command) in [('5', "DSPSAVF"), ('6', "RSTOBJ"), ('7', "RSTLIB")] {
            assert!(screen.handle_key(KeyCode::Char(opt).into()).next.is_none());
            let next = screen.handle_key(KeyCode::Enter.into());
            assert_eq!(next.next, Some(ScreenId::CommandPrompt));
            assert_eq!(next.data.unwrap(), format!("{command} SAVF(MON1)"));
        }
        screen.update(Err("CPF9802 Authority changed.".into()));
        assert!(screen.handle_key(KeyCode::F(4).into()).next.is_none());
        assert!(screen.table.is_empty());
    }

    #[test]
    fn rejects_unknown_status_invalid_cursor_injected_names_and_rejected_rows() {
        for name in ["A(B)", "../A", "MON1) LIB(Q", "abc", "B1234567890"] {
            assert!(decode(&[table(name)], "").is_err());
        }
        assert!(decode(&[table("A")], "A").is_err());
        let mut suspect = table("A");
        suspect.rows[0][3] = Some("VERIFIED".into());
        assert!(decode(&[suspect.clone()], "").is_err());
        suspect.rows[0] = vec![Some("A".into()), None, None, Some("REJECTED".into())];
        let mut screen = SaveFiles::new(SessionContext::new(48));
        screen.update(decode(&[suspect], ""));
        assert!(screen.handle_key(KeyCode::F(4).into()).next.is_none());
        let mut full = table("A");
        full.rows = (0..PAGE)
            .map(|n| table(&format!("A{n:04}")).rows.remove(0))
            .collect();
        let mut cursor = ResultTable {
            columns: vec!["AFTER".into()],
            rows: vec![vec![Some("A0126".into())]],
        };
        assert!(decode(&[full.clone(), cursor.clone()], "").is_err());
        cursor.rows[0][0] = Some("A0127".into());
        assert_eq!(
            decode(&[full, cursor], "").unwrap().next.as_deref(),
            Some("A0127")
        );
    }
}
