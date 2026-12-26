//! Closed operation contract for the existing integrated CL/DDS frontend.
use crate::data::{CatalogLookup, Field, FileDefinition, Result, Values};
use crate::service::{CommandOutput, ResultTable};
use std::collections::BTreeMap;

/// Required hooks retain the same job, authority and transaction. No driver types cross.
/// Physical cursors/locks and storage-specific journal implementation belong to the backend.
pub(crate) trait Operations: CatalogLookup {
    fn execute_overrides(&mut self, command: &str, raw: &str) -> Result<CommandOutput>;
    fn execute_record(&mut self, raw: &str) -> Result<CommandOutput>;
    fn sql(&mut self, raw: &str, library: &str) -> Result<CommandOutput>;
    fn begin(&mut self) -> Result<()>;
    fn commit(&mut self) -> Result<()>;
    fn rollback(&mut self) -> Result<()>;
    fn lookup(&self, library: &str, name: &str) -> Result<FileDefinition>;
    fn display_authorities(&self, file: &FileDefinition) -> Result<ResultTable>;
    fn check_user_authority(&self, file: &FileDefinition, user: &str, required: i16) -> Result<()>;
    fn change_authority(
        &self,
        file: &FileDefinition,
        user: Option<&str>,
        group: Option<&str>,
        value: Option<i16>,
    ) -> Result<()>;
    fn create_pf(
        &mut self,
        library: &str,
        name: &str,
        fields: Vec<Field>,
        keys: Vec<String>,
        unique: bool,
    ) -> Result<()>;
    fn create_pf_source(
        &mut self,
        library: &str,
        name: &str,
        fields: Vec<Field>,
        keys: Vec<String>,
        unique: bool,
        source: Option<&str>,
    ) -> Result<()>;
    fn create_lf(
        &mut self,
        library: &str,
        name: &str,
        base: &FileDefinition,
        keys: Vec<String>,
    ) -> Result<()>;
    fn create_lf_source(
        &mut self,
        library: &str,
        name: &str,
        base: &FileDefinition,
        keys: Vec<String>,
        source: Option<&str>,
    ) -> Result<()>;
    fn journal_receivers(
        &mut self,
        file: &FileDefinition,
        fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput>;
    fn journal_entries(
        &mut self,
        file: &FileDefinition,
        fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput>;
    fn describe_file(
        &mut self,
        file: &FileDefinition,
        fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput>;
    fn database_relations(
        &self,
        file: &FileDefinition,
        fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput>;
    fn field_information(&self, file: &FileDefinition) -> Result<ResultTable>;
    fn add_member(&mut self, file: &FileDefinition, member: &str) -> Result<()>;
    fn clear_member(&mut self, file: &FileDefinition, member: &str) -> Result<u64>;
    fn read_records(
        &mut self,
        file: &FileDefinition,
        member: &str,
        lock: bool,
    ) -> Result<ResultTable>;
    /// A provider must opt in to optimistic edits. Never silently drop a revision.
    fn read_for_edit(&mut self, _: &FileDefinition, _: &str, _: bool) -> Result<ResultTable> {
        Err(super::Error::parameter(
            "This provider cannot return row revisions",
        ))
    }
    fn update_reviewed(
        &mut self,
        _: &FileDefinition,
        _: &str,
        _: &Values,
        _: i64,
        _: &str,
    ) -> Result<i64> {
        Err(super::Error::parameter(
            "This provider cannot check row revisions",
        ))
    }
    fn write_record(
        &mut self,
        file: &FileDefinition,
        member: &str,
        values: &Values,
        rrn: Option<i64>,
    ) -> Result<i64>;
}
