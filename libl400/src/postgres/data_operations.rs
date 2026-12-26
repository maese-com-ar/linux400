//! PostgreSQL implementation of every shared operation; no new SQL or connections.
use super::{Error, Job};
use crate::data::operations::Operations;
use crate::data::{Field, FileDefinition, Result, Values};
use crate::service::{CommandOutput, ResultTable};
use std::collections::BTreeMap;

impl Operations for Job {
    fn execute_overrides(&mut self, command: &str, raw: &str) -> Result<CommandOutput> {
        // Override changes are applied only after all input checks pass.
        super::overrides::execute(self, command, raw).map_err(Error::before_command)
    }
    fn execute_record(&mut self, raw: &str) -> Result<CommandOutput> {
        super::records::execute(self, raw)
    }
    fn sql(&mut self, raw: &str, library: &str) -> Result<CommandOutput> {
        Job::sql(self, raw, library)
    }
    fn begin(&mut self) -> Result<()> {
        Job::begin(self)
    }
    fn commit(&mut self) -> Result<()> {
        Job::commit(self)
    }
    fn rollback(&mut self) -> Result<()> {
        Job::rollback(self)
    }
    fn lookup(&self, library: &str, name: &str) -> Result<FileDefinition> {
        // The command frontend resolves its target before dispatch. Direct
        // record operations (including OPEN after override consumption) still
        // use Job::lookup and do not inherit this pre-dispatch classification.
        self.find_file(library, name)?.ok_or_else(|| {
            Error::EmbeddedSql(crate::embedded_sql::wire::Fault::local(
                "42P01",
                "File not found",
            ))
        })
    }
    fn display_authorities(&self, file: &FileDefinition) -> Result<ResultTable> {
        Job::display_authorities(self, file)
    }
    fn check_user_authority(&self, file: &FileDefinition, user: &str, required: i16) -> Result<()> {
        Job::check_user_authority(self, file, user, required)
    }
    fn change_authority(
        &self,
        file: &FileDefinition,
        user: Option<&str>,
        group: Option<&str>,
        value: Option<i16>,
    ) -> Result<()> {
        Job::change_authority(self, file, user, group, value)
    }
    fn create_pf(
        &mut self,
        library: &str,
        name: &str,
        fields: Vec<Field>,
        keys: Vec<String>,
        unique: bool,
    ) -> Result<()> {
        Job::create_pf(self, library, name, fields, keys, unique)
    }
    fn create_pf_source(
        &mut self,
        library: &str,
        name: &str,
        fields: Vec<Field>,
        keys: Vec<String>,
        unique: bool,
        source: Option<&str>,
    ) -> Result<()> {
        Job::create_pf_source(self, library, name, fields, keys, unique, source)
    }
    fn create_lf(
        &mut self,
        library: &str,
        name: &str,
        base: &FileDefinition,
        keys: Vec<String>,
    ) -> Result<()> {
        Job::create_lf(self, library, name, base, keys)
    }
    fn create_lf_source(
        &mut self,
        library: &str,
        name: &str,
        base: &FileDefinition,
        keys: Vec<String>,
        source: Option<&str>,
    ) -> Result<()> {
        Job::create_lf_source(self, library, name, base, keys, source)
    }
    fn journal_receivers(
        &mut self,
        file: &FileDefinition,
        fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput> {
        Job::journal_receivers(self, file, fields)
    }
    fn journal_entries(
        &mut self,
        file: &FileDefinition,
        fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput> {
        Job::journal_entries(self, file, fields)
    }
    fn describe_file(
        &mut self,
        file: &FileDefinition,
        fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput> {
        Job::describe_file(self, file, fields)
    }
    fn database_relations(
        &self,
        file: &FileDefinition,
        fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput> {
        Job::database_relations(self, file, fields)
    }
    fn field_information(&self, file: &FileDefinition) -> Result<ResultTable> {
        Job::field_information(self, file)
    }
    fn add_member(&mut self, file: &FileDefinition, member: &str) -> Result<()> {
        Job::add_member(self, file, member)
    }
    fn clear_member(&mut self, file: &FileDefinition, member: &str) -> Result<u64> {
        Job::clear_member(self, file, member)
    }
    fn read_records(
        &mut self,
        file: &FileDefinition,
        member: &str,
        lock: bool,
    ) -> Result<ResultTable> {
        Job::read_records(self, file, member, lock)
    }
    fn read_for_edit(
        &mut self,
        file: &FileDefinition,
        member: &str,
        lock: bool,
    ) -> Result<ResultTable> {
        self.select_records(file, member, lock, true)
    }
    fn update_reviewed(
        &mut self,
        file: &FileDefinition,
        member: &str,
        values: &Values,
        rrn: i64,
        revision: &str,
    ) -> Result<i64> {
        self.write_record_checked(
            file,
            member,
            values,
            Some(rrn),
            Some(revision),
            Error::before_command,
        )
    }
    fn write_record(
        &mut self,
        file: &FileDefinition,
        member: &str,
        values: &Values,
        rrn: Option<i64>,
    ) -> Result<i64> {
        // Only lexical validation, before constructing or sending the write.
        self.write_record_checked(file, member, values, rrn, None, Error::before_command)
    }
}
