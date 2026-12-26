//! Opt-in, local block-mode adapter. Negotiation and the one-client socket
//! live in the development launcher. The application owns the authenticated
//! job and every editable screen coordinate. No login arrives on this pipe.
use super::{App, ScreenId};
use anyhow::{Context, Result, bail, ensure};
use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend, layout::Rect};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, BufRead, Read, Write},
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::Path,
};

/// The screen supplies the whole logical value. Scrolled text must never
/// become a replacement for the hidden part of an input.
#[derive(Debug)]
pub struct Input {
    pub(crate) id: usize,
    pub(crate) numeric: bool,
    pub(crate) row: u16,
    pub(crate) col: u16,
    pub(crate) width: u16,
    pub(crate) cursor: Option<usize>,
    pub(crate) value: String,
}

impl Input {
    pub(crate) fn command(area: Rect, value: &str, cursor: usize) -> Self {
        let line = crate::screens::classic::field_area(area, area.height - 4, 1);
        Self {
            id: 0,
            numeric: false,
            row: line.y + 1,
            col: line.x + 6,
            width: line.width - 6,
            cursor: Some(cursor),
            value: value.into(),
        }
    }

    fn editable(&self) -> bool {
        self.value.len() <= usize::from(self.width) && printable(&self.value)
    }
}

fn printable(value: &str) -> bool {
    value.bytes().all(|c| (32..=126).contains(&c))
}

fn columns(value: &Value) -> Result<u16> {
    Ok(value
        .as_u64()
        .context("Expected a coordinate")?
        .try_into()?)
}

struct Reply<'a> {
    key: KeyCode,
    changes: BTreeMap<u16, &'a str>,
    focus: Option<u16>,
}

fn response<'a>(fields: &[Input], message: &'a Value) -> Result<Reply<'a>> {
    let data = message.as_object().context("Expected a device response")?;
    ensure!(
        data.len() == 3 && data.contains_key("focus"),
        "Invalid device response"
    );
    let key = match message["key"].as_str().context("Expected a key")? {
        "Enter" => KeyCode::Enter,
        "PageDown" => KeyCode::PageDown,
        "PageUp" => KeyCode::PageUp,
        "Clear" => KeyCode::Null,
        name => {
            let number = name
                .strip_prefix('F')
                .context("Unsupported key")?
                .parse::<u8>()?;
            ensure!(
                (1..=24).contains(&number) && name == format!("F{number}"),
                "Unsupported key"
            );
            KeyCode::F(number)
        }
    };
    let allowed = |row| {
        fields
            .iter()
            .find(|field| field.row == row && field.editable())
    };
    let focus = if message["focus"].is_null() {
        None
    } else {
        let row = columns(&message["focus"])?;
        ensure!(allowed(row).is_some(), "Protected cursor address");
        Some(row)
    };
    let mut changes = BTreeMap::new();
    for change in message["changes"]
        .as_array()
        .context("Expected field updates")?
    {
        let [row, value] = change.as_array().context("Expected an edit")?.as_slice() else {
            bail!("Invalid field update");
        };
        let row = columns(row)?;
        let value = value.as_str().context("Expected a field value")?;
        let field = allowed(row).context("Protected field")?;
        ensure!(
            value.len() <= usize::from(field.width)
                && printable(value)
                && changes.insert(row, value).is_none(),
            "Invalid modified field"
        );
    }
    Ok(Reply {
        key,
        changes,
        focus,
    })
}

fn cell(s: &str) -> char {
    match s {
        "─" | "━" | "═" => '-',
        "│" | "┃" | "║" => '|',
        "┌" | "┐" | "└" | "┘" | "├" | "┤" | "┬" | "┴" | "┼" => '+',
        "…" => '~',
        s if s.len() == 1 && printable(s) => char::from(s.as_bytes()[0]),
        _ => '?',
    }
}

fn present(app: &mut App, size: Rect) -> Result<(Value, Vec<Input>)> {
    let mut terminal = Terminal::new(TestBackend::new(size.width, size.height))?;
    terminal.draw(|frame| app.render(frame))?;
    let fields = if app.help_visible {
        vec![]
    } else {
        app.current_screen
            .device_fields(Rect::new(0, 0, size.width, size.height - 1))
    };
    let mut lines: Vec<String> = terminal
        .backend()
        .buffer()
        .content()
        .chunks_exact(usize::from(size.width))
        .map(|row| row.iter().map(|c| cell(c.symbol())).collect())
        .collect();
    let mut addresses = Vec::new();
    for field in fields.iter().filter(|field| field.editable()) {
        let row = &mut lines[usize::from(field.row - 1)];
        let from = usize::from(field.col - 1);
        let width = usize::from(field.width);
        ensure!(
            row.as_bytes()[from - 1] == b' ' && row.as_bytes()[from + width] == b' ',
            "A terminal attribute would overwrite protected data"
        );
        row.replace_range(from..from + width, &format!("{:<width$}", field.value));
        let offset = field.cursor.map(|v| v.min(width - 1));
        addresses.push(json!([field.row, field.col, field.width, offset]));
    }
    if fields.iter().any(|field| !field.editable()) {
        *lines.last_mut().unwrap() = format!(
            "{:<w$}",
            "CPF0006 Long or non-ASCII input. Use Clear or F12.",
            w = usize::from(size.width)
        );
    }
    Ok((json!({"lines": lines, "fields": addresses}), fields))
}

fn accept(app: &mut App, fields: &[Input], data: &Value) -> Result<()> {
    // Validate the complete edit set before changing the first field.
    let reply = response(fields, data)?;
    if reply.key == KeyCode::Null {
        for field in fields {
            app.current_screen.device_edit(field.id, Some(""), false);
        }
        return Ok(());
    }
    if fields.iter().any(|field| !field.editable()) && !matches!(reply.key, KeyCode::F(1 | 3 | 12))
    {
        return Ok(());
    }
    if fields.iter().any(|f| {
        f.numeric
            && reply
                .changes
                .get(&f.row)
                .is_some_and(|s| !s.trim().bytes().all(|c| c.is_ascii_digit()))
    }) {
        app.session
            .set_last_message("CPF0006 Enter only digits in the Opt column.");
        return Ok(());
    }
    for field in fields {
        let value = reply.changes.get(&field.row).copied();
        let focus = reply.focus == Some(field.row);
        if value.is_some() || focus {
            app.current_screen.device_edit(field.id, value, focus);
        }
    }
    app.handle_key(reply.key.into());
    let screen = &mut app.current_screen;
    let unsupported = "CPF0006 Use the regular console for interactive program dialogs.";
    if screen.take_runtime_call().is_some() {
        screen.finish_runtime_call(Err(unsupported.into()));
    }
    if screen.take_order_action().is_some() {
        screen.finish_order_action(Err(unsupported.into()));
    }
    if screen.take_local_debug_request().is_some() {
        screen.finish_local_debug(Err(unsupported.into()));
    }
    Ok(())
}

fn local_job() -> Result<App> {
    let uid = l400::identity::current_uid();
    ensure!(
        uid >= 1000
            && uid == unsafe { libc::getuid() }
            && unsafe { libc::getgid() == libc::getegid() }
            && !Path::new("/etc/l400/installed").try_exists()?
            && std::env::var_os("L400_RUNTIME_FD").is_none()
            && std::env::var("L400_REQUIRE_RUNTIME").as_deref() == Ok("1"),
        "Use an unprivileged development account"
    );
    let path = std::path::PathBuf::from(
        std::env::var_os("L400_RUNTIME_SOCKET").context("Missing development socket")?,
    );
    let private = path
        .parent()
        .context("Missing socket directory")?
        .metadata()?;
    let socket = path.symlink_metadata()?;
    ensure!(
        path == path.canonicalize()?
            && socket.file_type().is_socket()
            && socket.uid() == uid
            && private.uid() == uid
            && private.mode() & 0o077 == 0,
        "Use a private runtime owned by this user"
    );
    let account = l400::identity::user_name(uid)?.context("Unknown account")?;
    let mut app = App::new();
    app.open_account(&account)?;
    Ok(app)
}

pub fn run() -> Result<()> {
    let size = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [s] if s == "80" => Rect::new(0, 0, 80, 24),
        [s] if s == "132" => Rect::new(0, 0, 132, 27),
        _ => bail!("Select 80 or 132 columns"),
    };
    let mut app = local_job()?;
    let job = app
        .session
        .snapshot()
        .runtime_job_id
        .context("Missing authenticated job")?;
    let mut source = io::stdin().lock();
    let mut sink = io::stdout().lock();
    while !app.should_exit {
        ensure!(
            app.current_screen_id != ScreenId::SignOn
                && !job.is_empty()
                && app.session.snapshot().runtime_job_id.as_ref() == Some(&job),
            "Terminal identity changed"
        );
        let (frame, fields) = present(&mut app, size)?;
        serde_json::to_writer(&mut sink, &frame)?;
        writeln!(sink)?;
        sink.flush()?;
        let mut line = String::new();
        let length = source.by_ref().take(16384).read_line(&mut line)?;
        if length == 0 {
            // Loss of transport is not an intentional sign-off.
            return Ok(());
        }
        ensure!(
            length < 16384 && line.ends_with('\n'),
            "Invalid input record"
        );
        accept(&mut app, &fields, &serde_json::from_str(&line)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::{cmd_line::CommandLine, main_menu::MainMenu};

    fn menu() -> App {
        let mut app = App::new();
        app.current_screen_id = ScreenId::MainMenu;
        app.current_screen = Box::new(MainMenu::with_session(app.session.clone()));
        app
    }

    #[test]
    fn a_malformed_or_protected_edit_aborts_the_entire_event() {
        for (width, height) in [(80, 24), (132, 27)] {
            let size = Rect::new(0, 0, width, height);
            let mut app = menu();
            let (original, fields) = present(&mut app, size).unwrap();
            let row = fields[0].row;
            for update in [
                json!([[row, "HELLO"], [1, "DENIED"]]),
                json!([[row, "A"], [row, "B"]]),
                json!([[row, "A\nB"]]),
                json!([[row, "雪"]]),
                json!([[row, "X".repeat(width.into())]]),
                json!([[row, null]]),
                json!([["1", "x"]]),
            ] {
                let message = json!({"changes":update,"focus":row,"key":"Enter"});
                assert!(accept(&mut app, &fields, &message).is_err());
                assert_eq!(present(&mut app, size).unwrap().0, original);
            }
            for key in ["F0", "F01", "F25", "enter", "Esc"] {
                assert!(response(&fields, &json!({"changes":[],"focus":null,"key":key})).is_err());
            }
            app.handle_key(KeyCode::F(1).into());
            assert!(present(&mut app, size).unwrap().1.is_empty());
        }
    }

    #[test]
    fn a_recovery_prompt_never_accepts_the_protected_source() {
        let mut app = menu();
        app.current_screen_id = ScreenId::CommandPrompt;
        app.current_screen = Box::new(CommandLine::journal_recovery(
            app.session.clone(),
            "L400JRNRCV FILE(QGPL/TEST) OP(RECOVER) RCV(FIRST) RCVID(7)",
        ));
        let size = Rect::new(0, 0, 80, 24);
        let (frame, fields) = present(&mut app, size).unwrap();
        let lines = frame["lines"].as_array().unwrap();
        let source = lines
            .iter()
            .position(|v| v.as_str().unwrap().contains("QGPL/TEST"))
            .unwrap()
            + 1;
        assert_eq!(fields.len(), 2);
        assert!(
            response(
                &fields,
                &json!({"changes":[[source,"OTHER"]],"focus":null,"key":"Enter"})
            )
            .is_err()
        );
        let target = fields.iter().find(|f| f.cursor.is_some()).unwrap();
        accept(
            &mut app,
            &fields,
            &json!({"changes":[[target.row,"QTEMP/CHECK"]],"focus":target.row,"key":"F11"}),
        )
        .unwrap();
        let (frame, _) = present(&mut app, size).unwrap();
        assert!(frame["lines"].as_array().unwrap().iter().any(|line| {
            let text = line.as_str().unwrap();
            text.contains("TOFILE") && text.contains("QTEMP/CHECK")
        }));
        assert!(app.current_screen.prompt_open());
    }

    #[test]
    fn scrolled_nonrepresentable_text_is_protected_until_cleared() {
        let mut app = menu();
        let size = Rect::new(0, 0, 80, 24);
        for input in ["WRKLIB".repeat(15), "CRTLIB LIB(X) TEXT('ñ')".into()] {
            for c in input.chars() {
                app.handle_key(KeyCode::Char(c).into());
            }
            let (frame, fields) = present(&mut app, size).unwrap();
            assert_eq!(frame["fields"], json!([]));
            assert!(!fields[0].editable());
            accept(
                &mut app,
                &fields,
                &json!({"changes":[],"focus":null,"key":"Enter"}),
            )
            .unwrap();
            assert_eq!(app.current_screen_id, ScreenId::MainMenu);
            accept(
                &mut app,
                &fields,
                &json!({"changes":[],"focus":null,"key":"Clear"}),
            )
            .unwrap();
            assert!(present(&mut app, size).unwrap().1[0].value.is_empty());
        }
    }

    #[test]
    fn subfile_addresses_select_only_the_rows_on_the_displayed_page() {
        use crate::widgets::SubfileTable;
        let mut table = SubfileTable::new(vec!["Opt", "Name"], vec![3, 16]);
        table.set_rows(
            (0..9)
                .map(|i| vec![String::new(), format!("ROW{i}")])
                .collect(),
        );
        let mut screen = Terminal::new(TestBackend::new(80, 24)).unwrap();
        assert!(table.device_fields().is_empty());
        table.select(5);
        screen
            .draw(|frame| table.render(frame, Rect::new(0, 7, 80, 6)))
            .unwrap();
        let page = table.device_fields();
        assert_eq!(
            page.iter().map(|f| (f.id, f.row)).collect::<Vec<_>>(),
            [(4, 9), (5, 10), (6, 11), (7, 12)]
        );
        assert_eq!(page[1].cursor, Some(0));
        table.device_edit(page[0].id, Some("5"), false);
        table.device_edit(page[2].id, Some("12"), true);
        assert_eq!(table.selected(), Some(6));
        assert_eq!(
            table.take_options(),
            [(4, "5".to_string()), (6, "12".into())]
        );
    }
}
