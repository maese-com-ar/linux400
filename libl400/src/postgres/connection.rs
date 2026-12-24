//! Bounded job queries. The administrator connection is never exposed here.
use super::{Result, invalid};
use crate::service::{CommandOutput, ResultTable};
use futures_util::StreamExt;
use postgres::{NoTls, Row, SimpleQueryMessage, types::ToSql};
use std::future::Future;
use std::time::Duration;

const DEADLINE: Duration = Duration::from_secs(30);
const MAX_RESULT: usize = 512 * 1024;

struct ColumnSize(usize);
impl<'a> postgres::types::FromSql<'a> for ColumnSize {
    fn from_sql(
        _: &postgres::types::Type,
        bytes: &'a [u8],
    ) -> std::result::Result<Self, Box<dyn std::error::Error + Sync + Send>> {
        Ok(Self(bytes.len()))
    }
    fn accepts(_: &postgres::types::Type) -> bool {
        true
    }
}

pub(crate) struct CloseWitness {
    origin: crate::service::data_authority::DataOrigin,
    facts: crate::service::sql_close::Facts,
}
impl CloseWitness {
    pub(crate) fn into_parts(
        self,
    ) -> (
        crate::service::data_authority::DataOrigin,
        crate::service::sql_close::Facts,
    ) {
        (self.origin, self.facts)
    }
}

type DriverResult = std::result::Result<(), std::sync::Arc<::postgres::Error>>;
fn native_failure(error: std::sync::Arc<::postgres::Error>) -> super::Error {
    let diagnostic = error.as_db_error().map(|e| crate::data::ServerDiagnostic {
        sqlstate: e.code().code().into(),
        message: e.message().into(),
    });
    super::Error::Database(crate::data::BackendFailure::new(
        "PostgreSQL",
        error,
        diagnostic,
    ))
}
#[derive(Clone)]
struct CloseOutcome {
    cancel_error: Option<std::sync::Arc<::postgres::Error>>,
    driver_error: Option<std::sync::Arc<::postgres::Error>>,
    driver_collected: bool,
    cancel_timed_out: bool,
    forced: bool,
    join_error: Option<std::sync::Arc<tokio::task::JoinError>>,
    collection_timed_out: bool,
    cancel_attempted: bool,
}
impl CloseOutcome {
    fn result(&self) -> Result<()> {
        if let Some(error) = self.driver_error.as_ref().or(self.cancel_error.as_ref()) {
            return Err(native_failure(error.clone()));
        }
        if let Some(error) = &self.join_error {
            return Err(super::Error::Database(crate::data::BackendFailure::new(
                "postgresql-driver-task",
                error.clone(),
                None,
            )));
        }
        if !self.driver_collected
            || self.cancel_timed_out
            || self.forced
            || self.collection_timed_out
        {
            return Err(invalid(
                "SQL close could not establish clean driver completion; backend/TX uncertain, no replay",
            ));
        }
        Ok(())
    }
}

pub(super) struct JobConnection {
    client: std::cell::RefCell<Option<std::sync::Arc<tokio_postgres::Client>>>,
    driver: std::cell::RefCell<Option<tokio::task::JoinHandle<DriverResult>>>,
    outcome: std::sync::Arc<std::sync::Mutex<Option<DriverResult>>>,
    first_failure: std::cell::Cell<Option<&'static str>>,
    closed: std::cell::RefCell<Option<CloseOutcome>>,
    health: crate::data::ResourceHealth,
    // Runtime/task/client teardown precedes the original capability.
    runtime: tokio::runtime::Runtime,
    authority: crate::service::DataAuthority,
}
impl JobConnection {
    pub fn connect(
        config: tokio_postgres::Config,
        authority: crate::service::DataAuthority,
        health: crate::data::ResourceHealth,
    ) -> Result<Self> {
        authority.check()?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (client, connection) = runtime.block_on(config.connect(NoTls))?;
        authority.check()?;
        let outcome = std::sync::Arc::new(std::sync::Mutex::new(None));
        let observed = outcome.clone();
        let ended_health = health.clone();
        let driver = runtime.spawn(async move {
            let result = connection.await.map_err(std::sync::Arc::new);
            ended_health.poison();
            if let Ok(mut first) = observed.lock()
                && first.is_none()
            {
                *first = Some(result.clone());
            }
            result
        });
        Ok(Self {
            client: std::cell::RefCell::new(Some(std::sync::Arc::new(client))),
            driver: std::cell::RefCell::new(Some(driver)),
            outcome,
            first_failure: std::cell::Cell::new(None),
            closed: std::cell::RefCell::new(None),
            health,
            runtime,
            authority,
        })
    }
    fn note_failure(&self, reason: &'static str) {
        self.health.poison();
        if self.first_failure.get().is_none() {
            self.first_failure.set(Some(reason));
        }
    }
    pub(super) fn failure_reason(&self) -> Option<&'static str> {
        self.first_failure.get()
    }
    pub(super) fn note_administrative_failure(&self) {
        self.note_failure("Administrative SQL phase uncertain; no replay");
    }
    fn check_poll(&self) -> Result<()> {
        self.authority.check()?;
        if !self.health.usable() || self.closed.borrow().is_some() {
            let outcome = self
                .outcome
                .lock()
                .map_err(|_| invalid("SQL driver status unavailable"))?;
            if let Some(Err(error)) = outcome.as_ref() {
                return Err(native_failure(error.clone()));
            }
            return Err(invalid(
                self.failure_reason()
                    .unwrap_or("Database session ended; no reconnect/replay"),
            ));
        }
        Ok(())
    }
    pub(super) fn check_entry(&self) -> Result<()> {
        if crate::cancellation::requested() {
            self.note_failure("Database request cancelled; effects/TX uncertain");
            let _ = self.close();
            return Err(invalid(
                "Database request cancelled; close outcome retained, no replay",
            ));
        }
        self.check_poll()?;
        self.runtime.block_on(async {
            tokio::task::yield_now().await;
        });
        self.check_poll()
    }
    fn run<'a, T>(
        &self,
        sql: &str,
        operation: impl FnOnce(
            std::sync::Arc<tokio_postgres::Client>,
        ) -> std::pin::Pin<Box<dyn Future<Output = Result<T>> + 'a>>,
    ) -> Result<T> {
        self.check_entry()?;
        struct UnwindFailure<'a>(&'a JobConnection);
        impl Drop for UnwindFailure<'_> {
            fn drop(&mut self) {
                if std::thread::panicking() {
                    self.0
                        .note_failure("SQL unwound; effects/TX uncertain, no replay");
                }
            }
        }
        let _unwind = UnwindFailure(self);
        // One internal handle clone to the SAME physical connection, consumed by
        // the one pending future; no reconnect or second SQL context.
        let client = self
            .client
            .borrow()
            .as_ref()
            .ok_or_else(|| invalid("SQL transport already closed"))?
            .clone();
        let result = self.runtime.block_on(async {
            let mut operation = operation(client);
            let deadline = tokio::time::Instant::now() + DEADLINE;
            loop {
                if let Err(error) = self.check_poll() {
                    break Err(error);
                }
                let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                if remaining.is_zero() {
                    self.note_failure("Database request timed out");
                    break Err(invalid(
                        "Database request deadline expired; effects/TX uncertain",
                    ));
                }
                if let Ok(result) =
                    tokio::time::timeout(remaining.min(Duration::from_millis(25)), &mut operation)
                        .await
                {
                    break Ok(result);
                }
            }
        });
        // The pending future and its client borrow must die before close takes it.
        match result {
            Ok(result) => {
                #[cfg(test)]
                super::test_observers::observe("job-after-result", sql);
                #[cfg(not(test))]
                let _ = sql;
                if matches!(&result,Err(super::Error::Database(e)) if e.diagnostic().is_none()) {
                    self.note_failure("SQL transport operation failed; first cause retained");
                }
                match result {
                    Err(error) => Err(error),
                    Ok(value) => {
                        if let Err(error) = self.check_poll() {
                            self.note_failure(
                                "SQL completed but final validation failed; effects uncertain",
                            );
                            self.cancel_and_close();
                            return Err(invalid(format!(
                                "SQL operation completed; final validation failed, no rollback/replay: {error}"
                            )));
                        }
                        Ok(value)
                    }
                }
            }
            Err(error) => {
                self.note_failure("SQL interrupted; effects/TX uncertain");
                self.cancel_and_close();
                Err(error)
            }
        }
    }
    pub(super) fn observation(&self) -> Option<CloseWitness> {
        let closed = self.closed.borrow();
        let record = closed.as_ref()?;
        let facts = crate::service::sql_close::Facts {
            cancel: if record.cancel_timed_out {
                "TIMED_OUT_UNKNOWN"
            } else if record.cancel_error.is_some() {
                "FAILED_UNKNOWN"
            } else if record.cancel_attempted {
                "SENT_LOCALLY"
            } else {
                "NOT_ATTEMPTED"
            },
            driver: if !record.driver_collected {
                "RETAINED_UNCOLLECTED"
            } else if record.forced {
                "COLLECTED_AFTER_ABORT"
            } else if record.driver_error.is_some() || record.join_error.is_some() {
                "COLLECTED_ERROR"
            } else {
                "COLLECTED_CLEAN"
            },
            handle: if record.driver_collected {
                "NO_PENDING_JOIN_OBSERVED"
            } else {
                "RETAINED"
            },
            result: if record.result().is_ok() {
                "RETURNED_SUCCESS"
            } else {
                "RETURNED_ERROR"
            },
        };
        Some(CloseWitness {
            origin: self.authority.close_origin()?,
            facts,
        })
    }
    #[cfg(test)]
    pub(super) fn fixture_driver_state(&self) -> (bool, bool) {
        let handle = self.driver.borrow();
        (
            handle.is_some(),
            handle.as_ref().is_some_and(|h| h.is_finished()),
        )
    }
    #[cfg(test)]
    pub(super) fn fixture_collect_retained(&self) -> Result<bool> {
        let Some(mut handle) = self.driver.borrow_mut().take() else {
            return Err(invalid("No retained handle"));
        };
        let result = self
            .runtime
            .block_on(async { tokio::time::timeout(Duration::from_secs(1), &mut handle).await });
        match result {
            Ok(Err(join)) => Ok(join.is_cancelled()),
            Ok(Ok(_)) => Ok(false),
            Err(_) => {
                *self.driver.borrow_mut() = Some(handle);
                Err(invalid("Test-only later collection still pending"))
            }
        }
    }
    pub(super) fn close(&self) -> Result<()> {
        if let Some(outcome) = self.closed.borrow().as_ref() {
            return outcome.result();
        }
        self.note_failure("SQL transport explicitly closed; transaction outcome not attested");
        let client = self.client.borrow_mut().take();
        let cancel_attempted = client.is_some();
        let (cancel_error, cancel_timed_out) = client
            .as_ref()
            .map(|client| {
                self.runtime.block_on(async {
                    match tokio::time::timeout(Duration::from_secs(2), async {
                        #[cfg(test)]
                        super::test_observers::close_delay("cancel").await;
                        client.cancel_token().cancel_query(NoTls).await
                    })
                    .await
                    {
                        Ok(Ok(())) => (None, false),
                        Ok(Err(error)) => (Some(std::sync::Arc::new(error)), false),
                        Err(_) => (None, true),
                    }
                })
            })
            .unwrap_or((None, false));
        drop(client);
        let mut record = CloseOutcome {
            cancel_error,
            cancel_timed_out,
            driver_error: None,
            driver_collected: false,
            forced: false,
            join_error: None,
            collection_timed_out: false,
            cancel_attempted,
        };
        let driver = self.driver.borrow_mut().take();
        if let Some(mut driver) = driver {
            self.runtime.block_on(async {
                match tokio::time::timeout(Duration::from_secs(2), &mut driver).await {
                    Ok(Ok(result)) => {
                        record.driver_collected = true;
                        record.driver_error = result.err();
                    }
                    Ok(Err(error)) => {
                        record.driver_collected = true;
                        record.join_error = Some(std::sync::Arc::new(error));
                    }
                    Err(_) => {
                        record.forced = true;
                        driver.abort();
                        match tokio::time::timeout(Duration::from_secs(1), async {
                            #[cfg(test)]
                            super::test_observers::close_delay("collect").await;
                            (&mut driver).await
                        })
                        .await
                        {
                            Ok(Ok(result)) => {
                                record.driver_collected = true;
                                record.driver_error = result.err();
                            }
                            Ok(Err(error)) => {
                                record.driver_collected = true;
                                record.join_error = Some(std::sync::Arc::new(error));
                            }
                            Err(_) => {
                                record.collection_timed_out = true;
                            }
                        }
                    }
                }
            });
            if !record.driver_collected {
                // The timed-out handle remains owned, never detached. Fallback
                // Drop aborts it and destroys the runtime before the authority.
                *self.driver.borrow_mut() = Some(driver);
            }
        }
        if record.driver_error.is_none()
            && let Ok(outcome) = self.outcome.lock()
            && let Some(Err(error)) = outcome.as_ref()
        {
            record.driver_error = Some(error.clone());
        }
        let result = record.result();
        *self.closed.borrow_mut() = Some(record);
        result
    }
    fn cancel_and_close(&self) {
        self.note_failure("SQL cancellation/result bound ended this Job; effects uncertain");
        let _ = self.close(); // First actual close outcome remains available explicitly.
    }

    pub fn query(&mut self, sql: &str, parameters: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
        let result = self.run(sql, |client| {
            Box::pin(async move {
                let stream = client.query_raw(sql, parameters.iter().copied()).await?;
                futures_util::pin_mut!(stream);
                let mut rows = Vec::new();
                let mut bytes = 0;
                while let Some(row) = stream.next().await {
                    let row = row?;
                    for index in 0..row.len() {
                        bytes += row
                            .try_get::<_, Option<ColumnSize>>(index)?
                            .map_or(6, |size| size.0 + 1);
                    }
                    if bytes > MAX_RESULT || rows.len() >= 1000 {
                        return Err(invalid("Record result limit exceeded; session ended"));
                    }
                    rows.push(row);
                }
                Ok(rows)
            })
        });
        if matches!(&result, Err(super::Error::Invalid(message)) if message.starts_with("Record result limit"))
        {
            self.note_failure("Record result limit exceeded");
            self.cancel_and_close();
        }
        result
    }
    pub fn query_one(&mut self, sql: &str, parameters: &[&(dyn ToSql + Sync)]) -> Result<Row> {
        self.run(sql, |client| {
            Box::pin(async move { Ok(client.query_one(sql, parameters).await?) })
        })
    }
    pub fn query_opt(
        &mut self,
        sql: &str,
        parameters: &[&(dyn ToSql + Sync)],
    ) -> Result<Option<Row>> {
        self.run(sql, |client| {
            Box::pin(async move { Ok(client.query_opt(sql, parameters).await?) })
        })
    }
    pub fn execute(&mut self, sql: &str, parameters: &[&(dyn ToSql + Sync)]) -> Result<u64> {
        self.run(sql, |client| {
            Box::pin(async move { Ok(client.execute(sql, parameters).await?) })
        })
    }
    pub fn batch_execute(&mut self, sql: &str) -> Result<()> {
        self.run(sql, |client| {
            Box::pin(async move { Ok(client.batch_execute(sql).await?) })
        })
    }

    pub fn sql(&mut self, sql: &str) -> Result<CommandOutput> {
        let result = self.run(sql, |client| Box::pin(async move {
            let stream = client.simple_query_raw(sql).await?;
            futures_util::pin_mut!(stream);
            let mut output = String::new();
            let mut tables: Vec<ResultTable> = Vec::new();
            let mut rows = 0;
            while let Some(message) = stream.next().await {
                let line = match message? {
                    SimpleQueryMessage::RowDescription(columns) => {
                        let columns = columns.iter().map(|c| c.name().to_string()).collect::<Vec<_>>();
                        let line = columns.join("\t");
                        tables.push(ResultTable { columns, rows: Vec::new() });
                        line
                    },
                    SimpleQueryMessage::Row(row) => {
                        rows += 1;
                        if rows > 1000 { return Err(invalid("SQL result limit exceeded; session ended. Check committed effects before retrying")); }
                        let values = (0..row.len()).map(|i| row.get(i).map(str::to_string)).collect::<Vec<_>>();
                        let line = values.iter().map(|v| v.as_deref().unwrap_or("<NULL>")).collect::<Vec<_>>().join("\t");
                        if let Some(table) = tables.last_mut() { table.rows.push(values); }
                        line
                    }
                    SimpleQueryMessage::CommandComplete(rows) => format!("{rows} row(s)"),
                    _ => continue,
                };
                if output.len() + line.len() + 1 > MAX_RESULT {
                    return Err(invalid("SQL result limit exceeded; session ended. Check committed effects before retrying"));
                }
                output.push_str(&line);
                output.push('\n');
            }
            Ok(CommandOutput { message: output, tables })
        }));
        if matches!(&result, Err(super::Error::Invalid(message)) if message.starts_with("SQL result limit"))
        {
            self.note_failure("SQL result limit exceeded");
            self.cancel_and_close();
        }
        result
    }
}

// Project SELECT columns to text using generated aliases. Host values remain
// extended-protocol parameters. This avoids lossy Rust numeric/JSON conversion.
fn text_projection(sql: &str, columns: usize) -> String {
    let aliases = (0..columns)
        .map(|i| format!("l400_c{i}"))
        .collect::<Vec<_>>();
    format!(
        "SELECT {} FROM (\n{sql}\n) AS l400_result({})",
        aliases
            .iter()
            .map(|a| format!("l400_result.{a}::text"))
            .collect::<Vec<_>>()
            .join(","),
        aliases.join(",")
    )
}
impl JobConnection {
    pub(super) fn is_usable(&self) -> bool {
        self.check_entry().is_ok()
    }
    pub(super) fn embedded_execute(
        &mut self,
        q: &crate::embedded_sql::wire::Query,
    ) -> Result<crate::embedded_sql::wire::Reply> {
        use crate::embedded_sql::wire::Reply;
        let parameters = q
            .parameters
            .iter()
            .map(|p| p as &(dyn ToSql + Sync))
            .collect::<Vec<_>>();
        if !q.rows {
            return self
                .execute(&q.sql, &parameters)
                .map(|affected_rows| Reply::Command { affected_rows });
        }
        let columns = self.run(&q.sql, |c| {
            Box::pin(async move { Ok(c.prepare(&q.sql).await?.columns().len()) })
        })?;
        if columns != q.columns || columns == 0 || columns > q.bounds.columns {
            return Err(super::Error::EmbeddedSql(
                crate::embedded_sql::wire::Fault::local(
                    "07002",
                    "SELECT output width differs from host contract; statement not executed",
                ),
            ));
        }
        self.embedded_rows(
            &text_projection(&q.sql, columns),
            &parameters,
            columns,
            &q.bounds,
        )
    }
    pub(super) fn embedded_open(
        &mut self,
        name: &str,
        q: &crate::embedded_sql::wire::Query,
    ) -> Result<usize> {
        let columns = self.run(&q.sql, |c| {
            Box::pin(async move { Ok(c.prepare(&q.sql).await?.columns().len()) })
        })?;
        if columns == 0 || columns > q.bounds.columns {
            return Err(super::Error::EmbeddedSql(
                crate::embedded_sql::wire::Fault::local(
                    "07002",
                    "Cursor output width exceeds host contract; cursor not opened",
                ),
            ));
        }
        let sql = format!(
            "DECLARE \"{name}\" NO SCROLL CURSOR WITHOUT HOLD FOR {}",
            text_projection(&q.sql, columns)
        );
        let parameters = q
            .parameters
            .iter()
            .map(|p| p as &(dyn ToSql + Sync))
            .collect::<Vec<_>>();
        self.execute(&sql, &parameters)?;
        Ok(columns)
    }
    pub(super) fn embedded_fetch(
        &mut self,
        name: &str,
        columns: usize,
        b: &crate::embedded_sql::wire::Bounds,
    ) -> Result<crate::embedded_sql::wire::Reply> {
        self.embedded_rows(&format!("FETCH NEXT FROM \"{name}\""), &[], columns, b)
    }
    fn embedded_rows(
        &mut self,
        sql: &str,
        parameters: &[&(dyn ToSql + Sync)],
        columns: usize,
        b: &crate::embedded_sql::wire::Bounds,
    ) -> Result<crate::embedded_sql::wire::Reply> {
        let result = self.run(sql, |c| {
            Box::pin(async move {
                let stream = c.query_raw(sql, parameters.iter().copied()).await?;
                futures_util::pin_mut!(stream);
                let mut rows = Vec::new();
                let mut bytes = 0;
                while let Some(row) = stream.next().await {
                    let row = row?;
                    if row.len() != columns || rows.len() >= 1000 {
                        return Err(invalid("Embedded SQL result bound exceeded"));
                    }
                    let mut values = Vec::new();
                    for i in 0..columns {
                        let size = row.try_get::<_, Option<ColumnSize>>(i)?.map_or(0, |s| s.0);
                        bytes += size;
                        if size > b.cell_bytes || bytes > b.result_bytes {
                            return Err(invalid("Embedded SQL result bound exceeded"));
                        }
                        values.push(row.try_get::<_, Option<String>>(i)?);
                    }
                    rows.push(values);
                }
                Ok(crate::embedded_sql::wire::Reply::Rows { columns, rows })
            })
        });
        // Existing connection-stop mechanism, no replay or implicit transaction control.
        if matches!(&result,Err(super::Error::Invalid(m)) if m.starts_with("Embedded SQL result bound"))
        {
            self.cancel_and_close();
        }
        result
    }
}
impl Drop for JobConnection {
    fn drop(&mut self) {
        self.health.poison();
        self.client.get_mut().take();
        if let Some(driver) = self.driver.get_mut().take() {
            driver.abort();
        }
        // No cancel query, rollback, await or success receipt in fallback Drop.
        // Runtime drops the owned tasks/socket before authority, no backend claim.
    }
}

#[cfg(test)]
mod embedded_projection_tests {
    use super::*;
    #[test]
    fn text_projection_uses_positions_and_never_inlines_host_parameters() {
        let q = "SELECT ($1::text)::numeric, $2::text -- comment";
        let out = text_projection(q, 2);
        assert!(out.contains(q));
        assert!(out.ends_with("\n) AS l400_result(l400_c0,l400_c1)"));
        assert!(out.starts_with("SELECT l400_result.l400_c0::text,l400_result.l400_c1::text"));
    }
}
