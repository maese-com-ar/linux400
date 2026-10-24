//! Read-only unsigned staging inventory. No maintenance process is launched.
use crate::{
    screens::{Screen, ScreenId, ScreenResult},
    style::*,
};
use l400::ptf::inventory::{self, Report};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    text::Line,
    widgets::{Block, Borders, List, ListItem, Paragraph},
};
const UNAVAILABLE: &str =
    "Apply/rollback unavailable: trusted signature and installed-state checks required.";
pub struct PtfMaintenanceScreen {
    ptf_list: Vec<PtfInfo>,
    selected_index: usize,
    scroll_offset: usize,
    status_message: String,
}
struct PtfInfo {
    id: String,
    name: String,
    version: String,
    status: &'static str,
    detail: String,
}
fn visible(value: &str) -> String {
    value
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}
fn field(value: &str, width: usize) -> String {
    use unicode_width::UnicodeWidthChar;
    let mut out = String::new();
    let mut used = 0;
    for c in visible(value).chars() {
        let n = c.width().unwrap_or(0);
        if used + n > width {
            break;
        }
        out.push(c);
        used += n;
    }
    out.extend(std::iter::repeat_n(' ', width - used));
    out
}

impl Default for PtfMaintenanceScreen {
    fn default() -> Self {
        Self::new()
    }
}
impl PtfMaintenanceScreen {
    pub fn new() -> Self {
        let mut s = Self::empty();
        s.load_ptf_list();
        s
    }
    fn empty() -> Self {
        Self {
            ptf_list: vec![],
            selected_index: 0,
            scroll_offset: 0,
            status_message: String::new(),
        }
    }
    fn set_inventory(&mut self, result: std::io::Result<Report>) {
        self.ptf_list.clear();
        self.selected_index = 0;
        self.scroll_offset = 0;
        let report = match result {
            Ok(r) => r,
            Err(e) => {
                self.status_message = format!("Inventory unavailable: {e}");
                return;
            }
        };
        let valid = report.archives.len();
        let rejected = report.rejected.len();
        for a in report.archives {
            self.ptf_list.push(PtfInfo {
                id: a.package.id,
                name: a.package.name,
                version: a.package.version,
                status: "UNSIGNED",
                detail: format!(
                    "Integrity checked; signature UNVERIFIED; {} files. No installed-state claim.",
                    a.files
                ),
            });
        }
        for a in report.rejected {
            self.ptf_list.push(PtfInfo {
                id: "-".into(),
                name: visible(&a.source.file_name().unwrap_or_default().to_string_lossy()),
                version: "-".into(),
                status: "REJECTED",
                detail: visible(&a.reason),
            });
        }
        self.status_message = format!(
            "{valid} unsigned staging archives; {rejected} rejected entries. Maintenance unavailable."
        );
    }
    fn load_ptf_list(&mut self) {
        self.set_inventory(inventory::inspect(std::path::Path::new(
            "/var/cache/l400/ptf",
        )));
    }
}
impl Screen for PtfMaintenanceScreen {
    fn render(&mut self, frame: &mut Frame) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(0),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(frame.area());
        let header = Paragraph::new(vec![
            Line::from("PTF ID     NAME                      VERSION    STATUS"),
            Line::from("Unsigned staging review; no installed inventory"),
        ])
        .block(
            Block::default()
                .title(" PTF Staging (read only) ")
                .borders(Borders::ALL)
                .border_style(STYLE_BORDER),
        )
        .style(STYLE_HEADER);
        frame.render_widget(header, chunks[0]);
        self.render_list(frame, chunks[1]);
        frame.render_widget(
            Paragraph::new(self.status_message.as_str()).style(STYLE_NORMAL),
            chunks[2],
        );
        frame.render_widget(
            Paragraph::new(" F3/F12=Exit   F5=Refresh   F6/F7=Unavailable ").style(STYLE_NORMAL),
            chunks[3],
        );
    }
    fn handle_key(&mut self, key: crossterm::event::KeyEvent) -> ScreenResult {
        use crossterm::event::KeyCode;
        match key.code {
            KeyCode::Up => {
                self.selected_index = self.selected_index.saturating_sub(1);
            }
            KeyCode::Down => {
                self.selected_index =
                    (self.selected_index + 1).min(self.ptf_list.len().saturating_sub(1));
            }
            KeyCode::F(5) => {
                self.load_ptf_list();
                return ScreenResult::none();
            }
            KeyCode::F(6) | KeyCode::F(7) | KeyCode::Enter => {
                self.status_message = UNAVAILABLE.into();
                return ScreenResult::none();
            }
            KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => {
                return ScreenResult::goto(ScreenId::MainMenu);
            }
            _ => return ScreenResult::none(),
        }
        if self.selected_index < self.scroll_offset {
            self.scroll_offset = self.selected_index;
        }
        if self.selected_index >= self.scroll_offset + 15 {
            self.scroll_offset = self.selected_index.saturating_sub(14);
        }
        if let Some(row) = self.ptf_list.get(self.selected_index) {
            self.status_message = row.detail.clone();
        }
        ScreenResult::none()
    }
}
impl PtfMaintenanceScreen {
    fn render_list(&self, frame: &mut Frame, area: Rect) {
        let items: Vec<ListItem> = self
            .ptf_list
            .iter()
            .skip(self.scroll_offset)
            .take(15)
            .enumerate()
            .map(|(i, p)| {
                let selected = self.scroll_offset + i == self.selected_index;
                ListItem::new(format!(
                    "{} {} {} {} {}",
                    if selected { ">" } else { " " },
                    field(&p.id, 10),
                    field(&p.name, 25),
                    field(&p.version, 10),
                    p.status
                ))
                .style(if selected {
                    STYLE_OPTION_SELECTED
                } else {
                    STYLE_OPTION
                })
            })
            .collect();
        frame.render_widget(
            List::new(items)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(STYLE_BORDER),
                )
                .style(STYLE_NORMAL),
            area,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    #[test]
    fn inventory_is_explicitly_unsigned_and_actions_never_enter_confirmation_or_execution() {
        let mut screen = PtfMaintenanceScreen::empty();
        screen.set_inventory(Ok(Report {
            archives: vec![inventory::Archive {
                source: "/fixture/PTF1.tgz".into(),
                package: l400::ptf::PtfPackage {
                    id: "PTF1".into(),
                    name: "Reviewed data".into(),
                    version: "B".into(),
                    origin_version: "A".into(),
                    target_version: "B".into(),
                    release_date: String::new(),
                    description: String::new(),
                },
                archive_sha256: "0".repeat(64),
                files: 1,
                payload_bytes: 4,
            }],
            rejected: vec![inventory::Rejected {
                source: "/fixture/bad.tgz".into(),
                reason: "Invalid staging".into(),
            }],
        }));
        assert_eq!(screen.ptf_list[0].status, "UNSIGNED");
        assert_eq!(screen.ptf_list[1].status, "REJECTED");
        for key in [KeyCode::F(6), KeyCode::F(7), KeyCode::Enter] {
            screen.handle_key(KeyEvent::new(key, KeyModifiers::NONE));
            assert_eq!(screen.status_message, UNAVAILABLE);
        }
        screen.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(screen.status_message, "Invalid staging");
        let backend = ratatui::backend::TestBackend::new(80, 12);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal.draw(|f| screen.render(f)).unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        assert!(text.contains("UNSIGNED"));
        assert!(text.contains("REJECTED"));
        assert!(!text.contains("APPLIED"));
    }
    #[test]
    fn empty_errors_and_control_characters_do_not_claim_a_clean_installed_system() {
        let mut screen = PtfMaintenanceScreen::empty();
        screen.set_inventory(Err(std::io::Error::other("unreadable cache")));
        assert!(screen.ptf_list.is_empty());
        assert!(screen.status_message.contains("unavailable"));
        screen.set_inventory(Ok(Report::default()));
        assert!(screen.status_message.contains("0 unsigned"));
        assert_eq!(visible("bad\x1bname"), "bad?name");
        assert_eq!(
            unicode_width::UnicodeWidthStr::width(field(&"界".repeat(30), 25).as_str()),
            25
        );
    }
}
