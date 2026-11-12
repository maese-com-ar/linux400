//! Finite administrative SQL. No raw Client/Transaction escapes a runtime borrow.
use super::*;
use crate::service::DataAuthority;
use std::sync::MutexGuard;

pub(super) trait Sql {
    fn query(&mut self, sql: &str, parameters: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>>;
    fn query_one(&mut self, sql: &str, parameters: &[&(dyn ToSql + Sync)]) -> Result<Row>;
    fn query_opt(&mut self, sql: &str, parameters: &[&(dyn ToSql + Sync)]) -> Result<Option<Row>>;
    fn execute(&mut self, sql: &str, parameters: &[&(dyn ToSql + Sync)]) -> Result<u64>;
    fn batch_execute(&mut self, sql: &str) -> Result<()>;
    fn column_names(&mut self, sql: &str) -> Result<Vec<String>>;
}
// Explicit adapters for existing bootstrap/offline helpers only. No runtime
// Borrow exposes either of these raw types; postgres::GenericClient is sealed.
macro_rules! raw_sql {
    ($kind:ty) => {
        impl Sql for $kind {
            fn query(&mut self, s: &str, p: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
                Ok(<$kind>::query(self, s, p)?)
            }
            fn query_one(&mut self, s: &str, p: &[&(dyn ToSql + Sync)]) -> Result<Row> {
                Ok(<$kind>::query_one(self, s, p)?)
            }
            fn query_opt(&mut self, s: &str, p: &[&(dyn ToSql + Sync)]) -> Result<Option<Row>> {
                Ok(<$kind>::query_opt(self, s, p)?)
            }
            fn execute(&mut self, s: &str, p: &[&(dyn ToSql + Sync)]) -> Result<u64> {
                Ok(<$kind>::execute(self, s, p)?)
            }
            fn batch_execute(&mut self, s: &str) -> Result<()> {
                Ok(<$kind>::batch_execute(self, s)?)
            }
            fn column_names(&mut self, s: &str) -> Result<Vec<String>> {
                Ok(<$kind>::prepare(self, s)?
                    .columns()
                    .iter()
                    .map(|c| c.name().to_ascii_uppercase())
                    .collect())
            }
        }
    };
}
raw_sql!(Client);
raw_sql!(::postgres::Transaction<'_>);

#[derive(Clone, Copy)]
struct Permit<'a> {
    database: &'a Database,
    authority: Option<&'a DataAuthority>,
    connection: Option<&'a connection::JobConnection>,
}
impl Permit<'_> {
    fn check(self) -> Result<()> {
        // Per-job cancellation must settle that Job even if the global Original
        // also observes the cancellation flag. Never revoke other Jobs.
        if let Some(c) = self.connection {
            c.check_entry()?;
        }
        self.database.check_lifetime()?;
        if let Some(a) = self.authority {
            a.check_database(self.database.lifetime.as_ref())?;
        }
        Ok(())
    }
    fn finish_sql<T>(
        self,
        sql: &str,
        result: std::result::Result<T, ::postgres::Error>,
    ) -> Result<T> {
        #[cfg(test)]
        if result.is_ok() {
            super::test_observers::observe("admin-after-sql", sql);
        }
        #[cfg(not(test))]
        let _ = sql;
        let value = self.finish(result)?;
        #[cfg(test)]
        super::test_observers::observe("admin-after-phase", sql);
        Ok(value)
    }
    fn finish<T>(self, result: std::result::Result<T, ::postgres::Error>) -> Result<T> {
        let value = match result {
            Ok(value) => value,
            Err(error) => {
                let fatal = error.is_closed()
                    || error
                        .as_db_error()
                        .is_none_or(|e| matches!(e.severity(), "FATAL" | "PANIC"));
                if fatal && let Some(c) = self.connection {
                    c.note_administrative_failure();
                }
                return Err(error.into());
            }
        };
        if let Err(error) = self.check() {
            if let Some(c) = self.connection {
                c.note_administrative_failure();
            }
            return Err(invalid(format!(
                "Administrative SQL completed; final validation failed; effects/TX uncertain, no replay: {error}"
            )));
        }
        Ok(value)
    }
}

pub(super) struct Borrow<'a> {
    guard: MutexGuard<'a, Administration>,
    permit: Permit<'a>,
}
impl Database {
    /// Actual owned administration backend identity for opt-in private SQL fixtures.
    #[cfg(test)]
    pub(crate) fn fixture_administration_pid(&self) -> Result<i32> {
        self.check_lifetime()?;
        let mut guard = self
            .administration
            .lock()
            .map_err(|_| invalid("Admin fixture lock unavailable"))?;
        let pid = guard
            .client
            .query_one("SELECT pg_backend_pid()", &[])?
            .get(0);
        self.check_lifetime()?;
        Ok(pid)
    }
    #[cfg(test)]
    pub(crate) fn with_fixture_admin_lock<T>(&self, run: impl FnOnce() -> T) -> T {
        let _guard = self.administration.lock().unwrap();
        run()
    }
    pub(super) fn admin_for<'a>(
        &'a self,
        authority: Option<&'a DataAuthority>,
        connection: Option<&'a connection::JobConnection>,
    ) -> Result<Borrow<'a>> {
        let permit = Permit {
            database: self,
            authority,
            connection,
        };
        permit.check()?;
        #[cfg(test)]
        super::test_observers::observe("admin-before-lock", "");
        let guard = self
            .administration
            .lock()
            .map_err(|_| invalid("Database administration unavailable"))?;
        permit.check()?; // Revalidate after waiting; never inspect/borrow raw externally.
        Ok(Borrow { guard, permit })
    }
}
impl Borrow<'_> {
    pub(super) fn principals(&self) -> &HashMap<u32, Vec<u32>> {
        &self.guard.principals
    }
    pub(super) fn database_id(&self) -> i64 {
        self.guard.database_id
    }
    pub(super) fn remember_principal(&mut self, uid: u32, groups: Vec<u32>) -> Result<()> {
        self.permit.check()?;
        self.guard.principals.insert(uid, groups);
        self.permit.check()
    }
    pub(super) fn transaction(&mut self) -> Result<Transaction<'_>> {
        self.permit.check()?;
        let permit = self.permit;
        #[cfg(test)]
        super::test_observers::observe("admin-before-begin", "borrow");
        let inner = self.guard.client.transaction()?;
        permit.check()?;
        Ok(Transaction { inner, permit })
    }
    pub(super) fn build_transaction(&mut self) -> Builder<'_> {
        Builder {
            inner: self.guard.client.build_transaction(),
            permit: self.permit,
        }
    }
}

pub(super) struct Builder<'a> {
    inner: ::postgres::TransactionBuilder<'a>,
    permit: Permit<'a>,
}
impl<'a> Builder<'a> {
    pub(super) fn isolation_level(mut self, value: ::postgres::IsolationLevel) -> Self {
        self.inner = self.inner.isolation_level(value);
        self
    }
    pub(super) fn read_only(mut self, value: bool) -> Self {
        self.inner = self.inner.read_only(value);
        self
    }
    pub(super) fn start(self) -> Result<Transaction<'a>> {
        self.permit.check()?;
        #[cfg(test)]
        super::test_observers::observe("admin-before-begin", "builder");
        let inner = self.inner.start()?;
        self.permit.check()?;
        Ok(Transaction {
            inner,
            permit: self.permit,
        })
    }
}

/// Preserves postgres's existing administrative TX rollback-on-drop behavior.
/// An error stays uncertain; this is NOT Job transport close or a rollback receipt.
pub(super) struct Transaction<'a> {
    inner: ::postgres::Transaction<'a>,
    permit: Permit<'a>,
}
impl Transaction<'_> {
    pub(super) fn rollback(self) -> Result<()> {
        self.permit.check()?;
        self.permit.finish(self.inner.rollback())
    }
    pub(super) fn commit(self) -> Result<()> {
        self.permit.check()?;
        self.permit.finish(self.inner.commit())
    }
}
macro_rules! guarded_sql {
    ($kind:ty,$field:ident) => {
        impl Sql for $kind {
            fn query(&mut self, s: &str, p: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
                self.permit.check()?;
                self.permit.finish_sql(s, self.$field.query(s, p))
            }
            fn query_one(&mut self, s: &str, p: &[&(dyn ToSql + Sync)]) -> Result<Row> {
                self.permit.check()?;
                self.permit.finish_sql(s, self.$field.query_one(s, p))
            }
            fn query_opt(&mut self, s: &str, p: &[&(dyn ToSql + Sync)]) -> Result<Option<Row>> {
                self.permit.check()?;
                self.permit.finish_sql(s, self.$field.query_opt(s, p))
            }
            fn execute(&mut self, s: &str, p: &[&(dyn ToSql + Sync)]) -> Result<u64> {
                self.permit.check()?;
                self.permit.finish_sql(s, self.$field.execute(s, p))
            }
            fn batch_execute(&mut self, s: &str) -> Result<()> {
                self.permit.check()?;
                self.permit.finish_sql(s, self.$field.batch_execute(s))
            }
            fn column_names(&mut self, s: &str) -> Result<Vec<String>> {
                self.permit.check()?;
                let result = self.$field.prepare(s).map(|v| {
                    v.columns()
                        .iter()
                        .map(|c| c.name().to_ascii_uppercase())
                        .collect()
                });
                self.permit.finish_sql(s, result)
            }
        }
    };
}
// Borrow's private guard contains the raw client; field proxy below is private
// and never returned. No Deref or raw mutable conversion is implemented.
impl Sql for Borrow<'_> {
    fn query(&mut self, s: &str, p: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
        self.permit.check()?;
        self.permit.finish_sql(s, self.guard.client.query(s, p))
    }
    fn query_one(&mut self, s: &str, p: &[&(dyn ToSql + Sync)]) -> Result<Row> {
        self.permit.check()?;
        self.permit.finish_sql(s, self.guard.client.query_one(s, p))
    }
    fn query_opt(&mut self, s: &str, p: &[&(dyn ToSql + Sync)]) -> Result<Option<Row>> {
        self.permit.check()?;
        self.permit.finish_sql(s, self.guard.client.query_opt(s, p))
    }
    fn execute(&mut self, s: &str, p: &[&(dyn ToSql + Sync)]) -> Result<u64> {
        self.permit.check()?;
        self.permit.finish_sql(s, self.guard.client.execute(s, p))
    }
    fn batch_execute(&mut self, s: &str) -> Result<()> {
        self.permit.check()?;
        self.permit
            .finish_sql(s, self.guard.client.batch_execute(s))
    }
    fn column_names(&mut self, s: &str) -> Result<Vec<String>> {
        self.permit.check()?;
        let result = self.guard.client.prepare(s).map(|v| {
            v.columns()
                .iter()
                .map(|c| c.name().to_ascii_uppercase())
                .collect()
        });
        self.permit.finish_sql(s, result)
    }
}
guarded_sql!(Transaction<'_>, inner);
