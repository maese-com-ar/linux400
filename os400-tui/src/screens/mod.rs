pub mod admin_views;
pub mod batch_registry;
pub mod classic;
pub mod cmd_line;
pub mod dsp_log;
pub mod dsp_pfm;
pub mod dsp_policy;
pub mod dtaq_viewer;
pub mod install_summary;
pub mod installed_profiles;
pub mod interactive_jobs;
#[cfg(test)]
pub(crate) mod job_test_support;
pub mod journal_receivers;
pub mod main_menu;
pub mod message_queue;
pub mod object_authority;
pub mod object_browser;
pub mod object_detail;
mod object_selector;
pub mod output_queues;
pub mod pdm_browser;
mod pool_console;
pub mod power_down;
pub mod ptf_maintenance;
mod retention_plan;
pub mod save_files;
pub mod sign_on;
mod source_references;
pub mod spool;
pub mod str_seu;
pub mod str_sql;
pub mod submit_job;
pub mod support_report;
pub mod system_panel;
pub mod work_mgmt;
pub mod writer_config;
pub mod writers;
pub mod wrk_job;
pub mod wrk_jobq;
pub mod wrk_lib;
pub mod wrk_mbr_pdm;
pub mod wrk_sysval;
pub mod wrk_usrprf;

use crossterm::event::KeyEvent;
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
};
use std::cell::Cell;

thread_local! {
    static SCREEN_AREA_OVERRIDE: Cell<Option<Rect>> = const { Cell::new(None) };
}

pub fn screen_area(frame: &Frame) -> Rect {
    SCREEN_AREA_OVERRIDE.get().unwrap_or_else(|| frame.area())
}

pub fn with_screen_area_override<T>(area: Rect, render: impl FnOnce() -> T) -> T {
    SCREEN_AREA_OVERRIDE.set(Some(area));
    let result = render();
    SCREEN_AREA_OVERRIDE.set(None);
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenId {
    SignOn,
    MainMenu,
    CommandMenu,
    PowerDown,
    WorkManagement,
    InteractiveJobs,
    WrkJob,
    WrkJobQueue,
    SaveFiles,
    JournalReceivers,
    JournalRecovery,
    WrkLib,
    ObjectBrowser,
    DataQueueViewer,
    MessageQueue,
    DspLog,
    DspPolicy,
    DspPfm,
    CommandLine,
    CommandPrompt,
    PdmBrowser,
    WrkMbrPdm,
    StrSeu,
    DisplaySource,
    StrSql,
    SubmitJob,
    ObjectDetail,
    ObjectAuthority,
    UserProfiles,
    WrkSysVal,
    PolicyAudit,
    OutputQueues,
    SpoolOutq,
    Writers,
    BatchRegistry,
    WriterConfigure,
    SystemPanel,
    InstallSummary,
    PtfMaintenance,
    SupportReport,
    Exit,
    /// Pop the navigation stack to return to the previous screen.
    Back,
}

#[derive(Clone, Debug)]
pub struct ScreenResult {
    pub next: Option<ScreenId>,
    pub data: Option<String>,
}

impl ScreenResult {
    pub fn none() -> Self {
        Self {
            next: None,
            data: None,
        }
    }

    pub fn goto(screen: ScreenId) -> Self {
        Self {
            next: Some(screen),
            data: None,
        }
    }

    pub fn with_data(screen: ScreenId, data: impl Into<String>) -> Self {
        Self {
            next: Some(screen),
            data: Some(data.into()),
        }
    }

    pub fn exit() -> Self {
        Self {
            next: Some(ScreenId::Exit),
            data: None,
        }
    }

    /// Navigate back to the previous screen in the stack.
    pub fn back() -> Self {
        Self {
            next: Some(ScreenId::Back),
            data: None,
        }
    }
}

pub trait Screen {
    fn prompt_open(&self) -> bool {
        false
    }
    fn prompt_submitted(&mut self) {}

    /// A block-mode terminal can only return values for declared inputs.
    /// All screens begin as protected output with function keys.
    #[cfg(feature = "terminal-5250")]
    fn device_fields(&mut self, _area: Rect) -> Vec<crate::app::block::Input> {
        self.device_table()
            .map(|table| table.device_fields())
            .unwrap_or_default()
    }
    #[cfg(feature = "terminal-5250")]
    fn device_edit(&mut self, id: usize, value: Option<&str>, focus: bool) {
        if let Some(table) = self.device_table() {
            table.device_edit(id, value, focus);
        }
    }
    #[cfg(feature = "terminal-5250")]
    fn device_table(&mut self) -> Option<&mut crate::widgets::SubfileTable> {
        None
    }

    fn take_order_action(&mut self) -> Option<main_menu::OrderAction> {
        None
    }
    fn finish_order_action(&mut self, _result: Result<String, String>) {}
    fn take_runtime_call(&mut self) -> Option<Vec<String>> {
        None
    }
    fn finish_runtime_call(&mut self, _result: Result<l400::service::Response, String>) {}
    /// Optional pure source-debug dialog. It never selects an installed program.
    fn take_local_debug_request(&mut self) -> Option<l400_source_tools::debugger::dialog::Request> {
        None
    }
    fn finish_local_debug(
        &mut self,
        _result: Result<l400_source_tools::debugger::dialog::Outcome, String>,
    ) {
    }

    /// A diagnostic displayed on this screen takes priority over the job
    /// status bar. F1 must never fetch new data or interpret user input.
    fn displayed_status(&self) -> Option<&str> {
        None
    }

    fn contextual_help(&self) -> Vec<String> {
        [
            "Enter confirms the selection or executes the command.",
            "Tab / Shift+Tab moves between input fields.",
            "Use the function keys listed on the current display.",
            "Shift+F1 through Shift+F12 sends F13 through F24.",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }

    fn activate(&mut self) -> ScreenResult {
        ScreenResult::none()
    }
    fn render(&mut self, frame: &mut Frame);
    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult;
}

/// Helper to center a widget within a given area.
pub fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let horizontal = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length((area.width.saturating_sub(width)) / 2),
            Constraint::Length(width.min(area.width)),
            Constraint::Length((area.width.saturating_sub(width)) / 2),
        ])
        .split(area);
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length((area.height.saturating_sub(height)) / 2),
            Constraint::Length(height.min(area.height)),
            Constraint::Length((area.height.saturating_sub(height)) / 2),
        ])
        .split(horizontal[1]);
    vertical[1]
}

mod source_compile;
