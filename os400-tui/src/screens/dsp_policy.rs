//! Authenticated runtime policy display. No ambient loader/QHST inference.
use crate::{
    screens::{Screen, ScreenResult, admin_views::AdminCommandView},
    session::SessionContext,
};
use crossterm::event::KeyEvent;
use ratatui::Frame;
pub struct DspPolicy {
    view: AdminCommandView,
}
impl DspPolicy {
    pub fn new() -> Self {
        Self::with_command(None, SessionContext::new(std::process::id() as u64))
    }
    pub fn with_command(data: Option<&str>, session: SessionContext) -> Self {
        Self {
            view: AdminCommandView::policy_audit(
                Some(data.unwrap_or("DSPPOLICY SCOPE(*RUNTIME)")),
                session,
            ),
        }
    }
}
impl Screen for DspPolicy {
    fn render(&mut self, frame: &mut Frame) {
        self.view.render(frame);
    }
    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        self.view.handle_key(key)
    }
    fn contextual_help(&self) -> Vec<String> {
        self.view.contextual_help()
    }
}
impl Default for DspPolicy {
    fn default() -> Self {
        Self::new()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::ScreenId;
    use crossterm::event::KeyCode;
    #[test]
    fn policy_prompt_keeps_explicit_scope_without_static_enforcement_claims() {
        let mut view =
            DspPolicy::with_command(Some("DSPPOLICY SCOPE(*RUNTIME)"), SessionContext::new(1));
        let prompt = view.handle_key(KeyEvent::from(KeyCode::F(4)));
        assert_eq!(prompt.next, Some(ScreenId::CommandPrompt));
        assert_eq!(prompt.data.as_deref(), Some("DSPPOLICY SCOPE(*RUNTIME)"));
        assert!(view.contextual_help().join(" ").contains("configured"));
    }
}
