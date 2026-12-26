use l400::read_loader_status;
use ratatui::{
    Frame,
    layout::Rect,
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::session::SessionContext;
use crate::style::*;

/// A global status bar displayed at the bottom of every screen.
///
/// Shows the authenticated job, enforcement mode and last CPF message.
pub struct StatusBar {
    session: SessionContext,
}

impl StatusBar {
    pub fn new(session: SessionContext) -> Self {
        Self { session }
    }

    /// Render the status bar into a single-line area.
    pub fn render(&self, frame: &mut Frame, area: Rect) {
        let state = self.session.snapshot();

        let mode = current_mode();
        let mode_label = mode.label();

        let mode = format!("{mode_label:>8}");
        let identity = state
            .runtime_job_id
            .as_ref()
            .map(|job| {
                format!(
                    "{:.10}/{:.10} {:.8}  ",
                    state.user_profile, state.current_library, job
                )
            })
            .unwrap_or_default();
        let message = state.last_message.as_deref().unwrap_or("");
        let available = usize::from(area.width).saturating_sub(mode.len() + 3 + identity.len());
        let text: String = message.chars().take(available).collect();
        let spans = vec![Span::styled(
            format!(" {identity}{text:<available$}  {mode}"),
            STYLE_STATUS_BAR,
        )];
        frame.render_widget(
            Paragraph::new(Line::from(spans)).style(STYLE_STATUS_BAR),
            area,
        );
    }
}

/// Current enforcement mode of the system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemMode {
    Full,
    Degraded,
    Dev,
}

impl SystemMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "FULL",
            Self::Degraded => "DEGRADED",
            Self::Dev => "DEV",
        }
    }
}

/// An installed system without a trusted loader is operating degraded.
pub fn current_mode() -> SystemMode {
    match read_loader_status() {
        Ok(status) => mode_from_status(&status),
        Err(_) if std::path::Path::new("/etc/l400/installed").exists() => SystemMode::Degraded,
        Err(_) => SystemMode::Dev,
    }
}

fn mode_from_status(status: &l400::LoaderStatus) -> SystemMode {
    match status.effective_profile() {
        "full" => SystemMode::Full,
        "dev" => SystemMode::Dev,
        _ => SystemMode::Degraded,
    }
}

/// A badge that displays the enforcement mode with semantic color.
pub struct ModeIndicator;

impl ModeIndicator {
    /// Render a compact mode indicator.
    pub fn render(frame: &mut Frame, area: Rect) {
        let mode = current_mode();
        let (label, style) = match mode {
            SystemMode::Full => (" FULL ", STYLE_MODE_FULL),
            SystemMode::Degraded => (" DEGRADED ", STYLE_MODE_DEGRADED),
            SystemMode::Dev => (" DEV ", STYLE_MODE_DEV),
        };
        frame.render_widget(Paragraph::new(label).style(style), area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attachment_does_not_promote_a_degraded_platform() {
        let mut status = l400::LoaderStatus::new("full", true, "active");
        status.effective_mode = Some("degraded".into());
        assert_eq!(mode_from_status(&status), SystemMode::Degraded);
        status.effective_mode = Some("full".into());
        status.known_gaps = Some("metadata-unprotected".into());
        assert_eq!(mode_from_status(&status), SystemMode::Degraded);
        status.known_gaps = Some("none".into());
        assert_eq!(mode_from_status(&status), SystemMode::Full);
        status.protection_active = false;
        assert_eq!(mode_from_status(&status), SystemMode::Degraded);
    }
    #[test]
    fn current_mode_returns_dev_when_loader_unavailable() {
        // In test environment, loader status file doesn't exist.
        assert_eq!(current_mode(), SystemMode::Dev);
    }
}
