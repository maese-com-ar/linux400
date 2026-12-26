//! Read-only IPL receipt and unsigned staging inventory. Never starts maintenance.
mod installed;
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
const UNAVAILABLE: &str = "Use rescue option 6 for signed maintenance. This screen is read only.";
pub struct PtfMaintenanceScreen {
    confirmed: bool,
    ptf_list: Vec<PtfInfo>,
    selected_index: usize,
    scroll_offset: usize,
    status_message: String,
    review: Option<String>,
    review_scroll: usize,
    review_height: usize,
    review_last: usize,
}
struct PtfInfo {
    id: String,
    name: String,
    version: String,
    status: &'static str,
    detail: String,
    content: Option<inventory::Archive>,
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

/// Read-only snapshot of the full verified staging report. Never stat/open a
/// destination or use content as permission; refresh invalidates the old view.
fn content_text(a: &inventory::Archive) -> String {
    use std::fmt::Write;
    let mut text = format!(
        "UNSIGNED staging snapshot; signature UNVERIFIED; application NOT_AUTHORIZED\nArchive: {:?}\nArchive SHA256: {}\nID: {}  Origin: {}  Target: {}\n{} files, {} payload bytes. F5 refreshes observations. No installed state.\n",
        a.source,
        a.archive_sha256,
        a.package.id,
        a.package.origin_version,
        a.package.target_version,
        a.files,
        a.payload_bytes
    );
    for (i, p) in a.payloads.iter().enumerate() {
        writeln!(
            text,
            "\nPayload {}/{}\nName: {:?}\nDestination: {:?}\nMode: {:04o}  Bytes: {}\nSHA256: {}",
            i + 1,
            a.payloads.len(),
            p.name,
            p.destination,
            p.mode,
            p.bytes,
            p.sha256
        )
        .expect("write String");
    }
    text
}
/// Hard-wrap without truncating a destination or guessing whitespace breaks.
/// Width counts terminal cells; source strings remain intact for review.
fn review_lines(text: &str, width: usize) -> Vec<Line<'static>> {
    use unicode_width::UnicodeWidthChar;
    let mut result = vec![];
    for line in text.lines() {
        let mut part = String::new();
        let mut used = 0;
        for c in visible(line).chars() {
            let cells = c.width().unwrap_or(0);
            if used + cells > width && !part.is_empty() {
                result.push(Line::from(std::mem::take(&mut part)));
                used = 0;
            }
            part.push(c);
            used += cells;
        }
        result.push(Line::from(part));
    }
    result
}

impl Default for PtfMaintenanceScreen {
    fn default() -> Self {
        Self::new()
    }
}
impl PtfMaintenanceScreen {
    pub fn new() -> Self {
        let mut s = Self::empty();
        if installed::installed() {
            s.load_level(installed::display());
        } else {
            s.load_ptf_list();
        }
        s
    }
    fn empty() -> Self {
        Self {
            confirmed: false,
            ptf_list: vec![],
            selected_index: 0,
            scroll_offset: 0,
            status_message: String::new(),
            review: None,
            review_scroll: 0,
            review_height: 1,
            review_last: 0,
        }
    }
    fn load_level(&mut self, text: Option<String>) {
        *self = Self::empty();
        self.confirmed = true;
        self.review = Some(text.unwrap_or_else(|| {
            "IPL receipt unavailable. Check the service and run DSPPTF in rescue.".into()
        }));
        self.status_message = UNAVAILABLE.into();
    }
    fn set_inventory(&mut self, result: std::io::Result<Report>) {
        self.confirmed = false;
        self.review = None;
        self.review_scroll = 0;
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
                id: a.package.id.clone(),
                name: a.package.name.clone(),
                version: a.package.version.clone(),
                status: "UNSIGNED",
                detail: format!(
                    "Integrity checked; signature UNVERIFIED; {} files. No installed-state claim.",
                    a.files
                ),
                content: Some(a),
            });
        }
        for a in report.rejected {
            self.ptf_list.push(PtfInfo {
                id: "-".into(),
                name: visible(&a.source.file_name().unwrap_or_default().to_string_lossy()),
                version: "-".into(),
                status: "REJECTED",
                detail: visible(&a.reason),
                content: None,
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
            .split(crate::screens::screen_area(frame));
        let (title, heading) = if self.confirmed {
            (" Installed PTFs (read only) ", "Software confirmed at IPL")
        } else {
            (
                " PTF Staging (read only) ",
                "PTF ID     NAME                      VERSION    STATUS",
            )
        };
        let header = Paragraph::new(heading)
            .block(
                Block::default()
                    .title(title)
                    .borders(Borders::ALL)
                    .border_style(STYLE_BORDER),
            )
            .style(STYLE_HEADER);
        frame.render_widget(header, chunks[0]);
        if let Some(text) = &self.review {
            let area = chunks[1];
            if area.width < 20 || area.height < 1 {
                frame.render_widget(
                    Paragraph::new("Enlarge viewport for complete payload review"),
                    area,
                );
            } else {
                let lines = review_lines(text, usize::from(area.width));
                self.review_height = usize::from(area.height);
                self.review_last = lines.len().saturating_sub(self.review_height);
                self.review_scroll = self.review_scroll.min(self.review_last);
                frame.render_widget(
                    Paragraph::new(
                        lines
                            .into_iter()
                            .skip(self.review_scroll)
                            .take(self.review_height)
                            .collect::<Vec<_>>(),
                    ),
                    area,
                );
            }
        } else {
            self.render_list(frame, chunks[1]);
        }
        frame.render_widget(
            Paragraph::new(self.status_message.as_str()).style(STYLE_NORMAL),
            chunks[2],
        );
        frame.render_widget(
            Paragraph::new(if self.confirmed {
                " Up/Down/PgUp/PgDn=Scroll  F5=Refresh  F10=Staging  F3/F12=Exit "
            } else if self.review.is_some() {
                " Up/Down/PgUp/PgDn/Home/End=Scroll F3/F12=Back "
            } else {
                " F3/F12=Exit F4=Payloads F5=Refresh F10=Installed "
            })
            .style(STYLE_NORMAL),
            chunks[3],
        );
    }
    fn handle_key(&mut self, key: crossterm::event::KeyEvent) -> ScreenResult {
        use crossterm::event::KeyCode;
        if key.code == KeyCode::F(10) {
            if self.confirmed {
                self.load_ptf_list();
            } else {
                self.load_level(installed::display());
            }
            return ScreenResult::none();
        }
        if self.confirmed {
            match key.code {
                KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => {
                    return ScreenResult::goto(ScreenId::MainMenu);
                }
                KeyCode::F(5) => {
                    self.load_level(installed::display());
                    return ScreenResult::none();
                }
                KeyCode::F(4) => return ScreenResult::none(),
                _ => {}
            }
        }
        if self.review.is_some() {
            match key.code {
                KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc | KeyCode::F(4) => {
                    self.review = None;
                    self.review_scroll = 0;
                }
                KeyCode::Up => self.review_scroll = self.review_scroll.saturating_sub(1),
                KeyCode::Down => {
                    self.review_scroll = self.review_scroll.saturating_add(1).min(self.review_last)
                }
                KeyCode::PageUp => {
                    self.review_scroll =
                        self.review_scroll.saturating_sub(self.review_height.max(1))
                }
                KeyCode::PageDown => {
                    self.review_scroll = self
                        .review_scroll
                        .saturating_add(self.review_height.max(1))
                        .min(self.review_last)
                }
                KeyCode::Home => self.review_scroll = 0,
                KeyCode::End => self.review_scroll = self.review_last,
                KeyCode::F(5) => self.load_ptf_list(),
                KeyCode::F(6) | KeyCode::F(7) | KeyCode::Enter => {
                    self.status_message = UNAVAILABLE.into()
                }
                _ => {}
            }
            return ScreenResult::none();
        }
        match key.code {
            KeyCode::F(4) => {
                if let Some(row) = self.ptf_list.get(self.selected_index) {
                    self.review = Some(match &row.content {
                        Some(a) => content_text(a),
                        None => format!(
                            "REJECTED: {}\n{}\nNo verified payload details available.",
                            row.name, row.detail
                        ),
                    });
                    self.review_scroll = 0;
                    self.review_last = 0;
                }
            }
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
                payloads: vec![],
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

#[cfg(test)]
mod content_tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    fn fixture() -> (tempfile::TempDir, std::path::PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("review.tgz");
        let hex = include_str!("../../tests/fixtures/ptf-content-review.tgz.hex").trim();
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect::<Vec<_>>();
        std::fs::write(&file, bytes).unwrap();
        (root, file)
    }
    fn key(s: &mut PtfMaintenanceScreen, k: KeyCode) {
        s.handle_key(KeyEvent::new(k, KeyModifiers::NONE));
    }
    fn draw(s: &mut PtfMaintenanceScreen, width: u16, height: u16) -> String {
        let mut t =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        t.draw(|f| {
            let content = Rect::new(0, 0, width, height - 1);
            crate::screens::with_screen_area_override(content, || s.render(f));
            // Match the last row reserved by App::render.
            f.render_widget(Paragraph::new("STATUS"), Rect::new(0, height - 1, width, 1));
        })
        .unwrap();
        t.backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect()
    }
    #[test]
    fn confirmed_level_and_missing_receipt_use_a_separate_view_at_both_widths() {
        for (width, height) in [(80, 24), (132, 27)] {
            let mut screen = PtfMaintenanceScreen::empty();
            screen.load_level(Some(
                "Confirmed level  0.2.1\nPTFVERIFY    0.2.0 -> 0.2.1".into(),
            ));
            let text = draw(&mut screen, width, height);
            assert!(text.contains("Installed PTFs") && text.contains("PTFVERIFY"));
            assert!(text.contains("F10=Staging") && !text.contains("UNSIGNED"));
            assert!(text.contains("F3/F12=Exit") && text.contains("STATUS"));
            key(&mut screen, KeyCode::F(4));
            assert_eq!(draw(&mut screen, width, height), text);
            screen.set_inventory(Ok(Report::default()));
            let staging = draw(&mut screen, width, height);
            assert!(staging.contains("PTF Staging") && !staging.contains("PTFVERIFY"));
            assert!(staging.contains("F10=Installed"));
            screen.load_level(None);
            let unavailable = draw(&mut screen, width, height);
            assert!(
                unavailable.contains("IPL receipt unavailable") && !unavailable.contains("0.2.1")
            );
        }
    }

    #[test]
    fn real_archive_report_reaches_scrollable_full_content_view_without_maintenance() {
        let (root, _) = fixture();
        let report = inventory::inspect(root.path()).unwrap();
        assert!(report.rejected.is_empty());
        let expected = report.archives[0].payloads.clone();
        assert_eq!(expected.len(), 3);
        let mut s = PtfMaintenanceScreen::empty();
        s.set_inventory(Ok(report));
        key(&mut s, KeyCode::F(4));
        let text = s.review.as_ref().unwrap().clone();
        assert!(text.contains("UNSIGNED"));
        assert!(text.contains("NOT_AUTHORIZED"));
        assert!(text.contains("Mode: 0000"));
        assert!(text.contains("Mode: 0755"));
        for p in &expected {
            assert!(text.contains(&format!("{:?}", p.destination)));
            assert!(text.contains(&p.sha256));
        }
        for width in [80, 132] {
            let lines = review_lines(&text, width);
            let reconstructed = lines
                .iter()
                .flat_map(|l| l.spans.iter())
                .map(|s| s.content.as_ref())
                .collect::<String>();
            assert_eq!(reconstructed, text.lines().map(visible).collect::<String>());
            for line in lines {
                let width_used = line
                    .spans
                    .iter()
                    .map(|s| unicode_width::UnicodeWidthStr::width(s.content.as_ref()))
                    .sum::<usize>();
                assert!(width_used <= width);
            }
            key(&mut s, KeyCode::Home);
            let top = draw(&mut s, width as u16, 24);
            assert!(top.contains("UNSIGNED staging"));
            key(&mut s, KeyCode::End);
            let last = draw(&mut s, width as u16, 24);
            assert!(s.review_scroll > 0);
            assert!(last.contains(&expected[2].sha256));
            key(&mut s, KeyCode::PageUp);
            assert!(s.review_scroll < s.review_last);
            key(&mut s, KeyCode::PageDown);
            assert_eq!(s.review_scroll, s.review_last);
        }
        for k in [KeyCode::F(6), KeyCode::F(7), KeyCode::Enter] {
            key(&mut s, k);
            assert_eq!(s.status_message, UNAVAILABLE);
            assert_eq!(s.review.as_ref().unwrap(), &text);
        }
        key(&mut s, KeyCode::F(12));
        assert!(s.review.is_none());
        assert_eq!(s.ptf_list.len(), 1);
        assert_eq!(s.selected_index, 0);
        key(&mut s, KeyCode::F(4));
        s.set_inventory(Err(std::io::Error::other("changed cache")));
        assert!(s.review.is_none());
        assert!(s.ptf_list.is_empty());
        assert!(s.status_message.contains("unavailable"));
    }
    #[test]
    fn corrupt_archive_cannot_open_a_verified_payload_view() {
        let (root, file) = fixture();
        let mut bytes = std::fs::read(&file).unwrap();
        let n = bytes.len();
        bytes[n - 8] ^= 1;
        std::fs::write(&file, bytes).unwrap();
        let report = inventory::inspect(root.path()).unwrap();
        assert!(report.archives.is_empty());
        assert_eq!(report.rejected.len(), 1);
        let mut s = PtfMaintenanceScreen::empty();
        s.set_inventory(Ok(report));
        key(&mut s, KeyCode::F(4));
        let text = s.review.as_ref().unwrap();
        assert!(text.contains("REJECTED"));
        assert!(text.contains("No verified payload"));
        assert!(!text.contains("Mode:"));
    }
    #[test]
    fn review_handles_resize_empty_list_and_small_viewports_without_discarding_content() {
        let mut s = PtfMaintenanceScreen::empty();
        key(&mut s, KeyCode::F(4));
        assert!(s.review.is_none());
        draw(&mut s, 1, 1);
        let (root, _) = fixture();
        s.set_inventory(inventory::inspect(root.path()));
        key(&mut s, KeyCode::F(4));
        let original = s.review.clone();
        draw(&mut s, 80, 12);
        key(&mut s, KeyCode::End);
        draw(&mut s, 132, 27);
        assert!(s.review_scroll <= s.review_last);
        draw(&mut s, 19, 5);
        assert_eq!(s.review, original);
        draw(&mut s, 80, 24);
        key(&mut s, KeyCode::Home);
        assert_eq!(s.review_scroll, 0);
        key(&mut s, KeyCode::F(3));
        assert!(s.review.is_none());
    }
}
