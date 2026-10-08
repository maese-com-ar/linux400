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

pub(super) struct JobConnection {
    runtime: tokio::runtime::Runtime,
    client: tokio_postgres::Client,
    driver: tokio::task::JoinHandle<()>,
    failed: std::cell::Cell<bool>,
}

impl JobConnection {
    pub fn connect(config: tokio_postgres::Config) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (client, connection) = runtime.block_on(config.connect(NoTls))?;
        let driver = runtime.spawn(async move {
            let _ = connection.await;
        });
        Ok(Self {
            runtime,
            client,
            driver,
            failed: std::cell::Cell::new(false),
        })
    }

    fn run<'a, T>(
        &'a self,
        operation: impl FnOnce(
            &'a tokio_postgres::Client,
        ) -> std::pin::Pin<Box<dyn Future<Output = Result<T>> + 'a>>,
    ) -> Result<T> {
        if self.failed.get() {
            return Err(invalid("Database session ended; reconnect required"));
        }
        let result = self.runtime.block_on(async {
            let mut operation = operation(&self.client);
            let deadline = tokio::time::Instant::now() + DEADLINE;
            loop {
                if crate::cancellation::requested() {
                    break Err(true);
                }
                let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                if remaining.is_zero() {
                    break Err(false);
                }
                // Retain the same future across short polls; SQL is never replayed.
                if let Ok(result) =
                    tokio::time::timeout(remaining.min(Duration::from_millis(25)), &mut operation)
                        .await
                {
                    break Ok(result);
                }
            }
        });
        match result {
            Ok(result) => result,
            Err(cancelled) => {
                self.cancel_and_close();
                Err(invalid(if cancelled {
                    "Database request cancelled; service stopping. Check committed effects before retrying"
                } else {
                    "Database request timed out; session ended. Check committed effects before retrying"
                }))
            }
        }
    }

    fn cancel_and_close(&self) {
        if self.failed.replace(true) {
            return;
        }
        self.runtime.block_on(async {
            let _ = tokio::time::timeout(
                Duration::from_secs(2),
                self.client.cancel_token().cancel_query(NoTls),
            )
            .await;
        });
        self.driver.abort();
        // Poll the cancellation so the socket closes before catalog cleanup.
        self.runtime.block_on(async {
            tokio::task::yield_now().await;
        });
    }

    pub fn query(&mut self, sql: &str, parameters: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
        let result = self.run(|client| {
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
            self.cancel_and_close();
        }
        result
    }
    pub fn query_one(&mut self, sql: &str, parameters: &[&(dyn ToSql + Sync)]) -> Result<Row> {
        self.run(|client| Box::pin(async move { Ok(client.query_one(sql, parameters).await?) }))
    }
    pub fn query_opt(
        &mut self,
        sql: &str,
        parameters: &[&(dyn ToSql + Sync)],
    ) -> Result<Option<Row>> {
        self.run(|client| Box::pin(async move { Ok(client.query_opt(sql, parameters).await?) }))
    }
    pub fn execute(&mut self, sql: &str, parameters: &[&(dyn ToSql + Sync)]) -> Result<u64> {
        self.run(|client| Box::pin(async move { Ok(client.execute(sql, parameters).await?) }))
    }
    pub fn batch_execute(&mut self, sql: &str) -> Result<()> {
        self.run(|client| Box::pin(async move { Ok(client.batch_execute(sql).await?) }))
    }

    pub fn sql(&mut self, sql: &str) -> Result<CommandOutput> {
        let result = self.run(|client| Box::pin(async move {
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
            self.cancel_and_close();
        }
        result
    }
}

impl Drop for JobConnection {
    fn drop(&mut self) {
        self.cancel_and_close();
    }
}
