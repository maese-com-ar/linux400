//! PostgreSQL data service: one restricted connection per job, shared by SQL and
//! record operations. Catalog/DDL administration never uses the SQL connection.

use crate::service::{CommandOutput, ResultTable};
use ::postgres::{Client, NoTls, Row, types::ToSql};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::Read;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod admin;
mod authority;
#[cfg(test)]
pub(crate) mod test_observers;
use admin::Sql;
pub mod backup;
mod catalog;
mod copy;
mod descriptions;
mod integrity;
mod journal;
mod journal_receivers;
mod metadata;
mod overrides;
mod records;
mod signoff;
mod temporal;
mod transfer;
pub(crate) use crate::data::CopyTarget;
pub mod commands;
mod connection;
pub(crate) use connection::CloseWitness;
mod embedded_sql;

const CATALOG_VERSION: i32 = 8;
const OWNER_LOCK: i64 = 0x4c34303044415441;
pub use crate::data::FIRST_MEMBER;
use crate::data::name;

pub use crate::data::{Error, Field, FieldType, FileDefinition, Result, Values};
mod data_contracts;
mod data_operations;
mod data_session;

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}

fn identifier(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}
fn literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}
fn table(id: i64) -> String {
    format!("l400_data.pf_{id}")
}

// Like a positioned record cursor, a short-lived edit must identify the
// observed tuple, including another update by the very same transaction.
// The caller supplies the revision only as a bound value. It grants no rights.
fn row_revision(id: i64) -> String {
    format!("'{id}:' || tableoid::text || ':' || xmin::text || ':' || ctid::text")
}
fn key_order(keys: &[String], descending: &[String], alias: &str, reverse: bool) -> Vec<String> {
    keys.iter()
        .map(|key| {
            format!(
                "{alias}{} {}",
                identifier(&key.to_ascii_lowercase()),
                if descending.contains(key) ^ reverse {
                    "DESC NULLS FIRST"
                } else {
                    "ASC NULLS LAST"
                }
            )
        })
        .collect()
}

fn source_directions(source: Option<&str>, keys: &[String]) -> Result<Vec<String>> {
    let Some(source) = source else {
        return Ok(Vec::new());
    };
    let definition = crate::dds::parse(source).map_err(|e| invalid(e.to_string()))?;
    if definition.keys != keys {
        return Err(invalid("DDS keys differ from compiled definition"));
    }
    Ok(definition.descending)
}

fn random_secret() -> Result<String> {
    let mut bytes = [0u8; 32];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn create_pf_storage(
    transaction: &mut impl admin::Sql,
    id: i64,
    fields: &[Field],
    keys: &[String],
    descending: &[String],
    unique: bool,
) -> Result<()> {
    let definitions = fields
        .iter()
        .map(|field| {
            Ok(format!(
                "{} {} {} {}",
                identifier(&field.name.to_ascii_lowercase()),
                field.kind.sql()?,
                if field.nullable { "" } else { "NOT NULL" },
                if matches!(field.kind, FieldType::Decimal { .. }) {
                    format!(
                        "CHECK ({} <> 'NaN'::numeric)",
                        identifier(&field.name.to_ascii_lowercase())
                    )
                } else {
                    field
                        .kind
                        .temporal_constraint(&identifier(&field.name.to_ascii_lowercase()))
                        .unwrap_or_default()
                }
            ))
        })
        .collect::<Result<Vec<_>>>()?
        .join(",");
    let physical = table(id);
    let key_clause = if keys.is_empty() || !unique {
        String::new()
    } else {
        format!(
            ", UNIQUE(_member,{})",
            keys.iter()
                .map(|key| identifier(&key.to_ascii_lowercase()))
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    transaction.batch_execute(&format!("CREATE TABLE {physical} (_member text NOT NULL DEFAULT 'PF_MEMBER', _rrn bigint NOT NULL, {definitions}, PRIMARY KEY(_member,_rrn){key_clause})"))?;
    if !keys.is_empty() && (!unique || !descending.is_empty()) {
        let columns = key_order(keys, descending, "", false).join(",");
        transaction.batch_execute(&format!(
            "CREATE INDEX pf_key_{id} ON {physical}(_member,{columns},_rrn)"
        ))?;
    }
    Ok(())
}

fn install_lf_interface(
    transaction: &mut impl admin::Sql,
    id: i64,
    base: &FileDefinition,
    sql_schema: &str,
    file: &str,
    keys: &[String],
    descending: &[String],
) -> Result<()> {
    let keys = key_order(keys, descending, "", false).join(",");
    let columns = base
        .fields
        .iter()
        .map(|f| identifier(&f.name.to_ascii_lowercase()))
        .collect::<Vec<_>>()
        .join(",");
    let table = table(base.id);
    transaction.batch_execute(&format!(
        "CREATE INDEX lf_{id} ON {table}(_member,{keys},_rrn);
         CREATE VIEW {}.{} WITH (security_invoker=true) AS SELECT _rrn AS rrn,{columns} FROM {table} WHERE _member='PF_MEMBER'",
        identifier(sql_schema), identifier(&file.to_ascii_lowercase())))?;
    Ok(())
}

fn install_pf_interface(
    client: &mut impl admin::Sql,
    id: i64,
    schema: &str,
    file: &str,
    fields: &[Field],
    grantee: &str,
) -> Result<()> {
    let physical = table(id);
    client.batch_execute(&format!("CREATE TRIGGER assign_rrn BEFORE INSERT OR UPDATE ON {physical} FOR EACH ROW EXECUTE FUNCTION l400_catalog.assign_rrn('{id}');
        CREATE TRIGGER capture_record AFTER INSERT OR UPDATE OR DELETE ON {physical} FOR EACH ROW EXECUTE FUNCTION l400_catalog.capture_record('{id}');
        CREATE VIEW {}.{} WITH (security_invoker=true) AS SELECT _rrn AS rrn,{} FROM {physical} WHERE _member='PF_MEMBER' WITH LOCAL CHECK OPTION;
        GRANT SELECT,INSERT,UPDATE,DELETE ON {physical},{}.{} TO {}",
        identifier(schema),identifier(&file.to_ascii_lowercase()),fields.iter().map(|field|identifier(&field.name.to_ascii_lowercase())).collect::<Vec<_>>().join(","),identifier(schema),identifier(&file.to_ascii_lowercase()),identifier(grantee)))?;
    Ok(())
}

impl FileDefinition {
    fn from_row(row: &Row) -> Result<Self> {
        Ok(Self {
            id: row.get("id"),
            library: row.get("library"),
            name: row.get("name"),
            fields: serde_json::from_str(row.get("fields_json"))?,
            keys: serde_json::from_str(row.get("keys_json"))?,
            descending: serde_json::from_str(row.get("descending_json"))?,
            base_id: row.get("base_id"),
            owner_uid: row.get("owner_uid"),
            dds_source: row.get("dds_source"),
        })
    }
    fn physical_id(&self) -> i64 {
        self.base_id.unwrap_or(self.id)
    }
}

struct Administration {
    client: Client,
    principals: HashMap<u32, Vec<u32>>,
    database_id: i64,
}

pub struct Database {
    config: tokio_postgres::Config,
    administration: Mutex<Administration>,
    // All physical administration state drops before this original authority.
    lifetime: Option<crate::service::lifetime::Lease>,
}

fn load_config(path: &Path) -> Result<tokio_postgres::Config> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o077 != 0
    {
        return Err(invalid(
            "Database configuration must be private and owned by the service",
        ));
    }
    parse_config(file)
}

fn load_pipe_config(pipe: File) -> Result<tokio_postgres::Config> {
    let metadata = pipe.metadata()?;
    if !metadata.file_type().is_fifo()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o077 != 0
    {
        return Err(invalid(
            "Expected a private database configuration pipe owned by the service",
        ));
    }
    parse_config(pipe)
}

fn parse_config(input: impl Read) -> Result<tokio_postgres::Config> {
    let mut source = String::new();
    input.take(65537).read_to_string(&mut source)?;
    if source.len() > 65536 {
        return Err(invalid("Database configuration too large"));
    }
    let mut config: tokio_postgres::Config = source
        .trim()
        .parse()
        .map_err(|_| invalid("Invalid PostgreSQL connection configuration"))?;
    if config.get_hosts().is_empty()
        || config
            .get_hosts()
            .iter()
            .any(|host| !matches!(host, ::postgres::config::Host::Unix(_)))
        || config.get_user().is_none()
        || config.get_dbname().is_none()
    {
        return Err(invalid(
            "An explicit local Unix socket, database and administrator are required",
        ));
    }
    config.connect_timeout(Duration::from_secs(5));
    config.options("-c statement_timeout=5000 -c lock_timeout=2000");
    Ok(config)
}

impl Database {
    pub fn from_config_file(path: &Path) -> Result<Arc<Self>> {
        Self::from_config_bound(|| load_config(path), None)
    }
    pub(crate) fn from_config_file_with_lifetime(
        path: &Path,
        lifetime: crate::service::lifetime::Lease,
    ) -> Result<Arc<Self>> {
        Self::from_config_bound(|| load_config(path), Some(lifetime))
    }
    pub(crate) fn from_config_pipe_with_lifetime(
        pipe: File,
        lifetime: crate::service::lifetime::Lease,
    ) -> Result<Arc<Self>> {
        Self::from_config_bound(|| load_pipe_config(pipe), Some(lifetime))
    }
    fn check_binding(lifetime: Option<&crate::service::lifetime::Lease>) -> Result<()> {
        match lifetime {
            Some(original) => {
                original.check()?;
                if crate::storage::runtime_lifetime()
                    .is_some_and(|caller| !caller.same_original(original))
                {
                    return Err(invalid("Database belongs to another Original"));
                }
                Ok(())
            }
            None => Ok(crate::storage::ResourceLease::require_standalone_scope()?),
        }
    }
    fn check_lifetime(&self) -> Result<()> {
        Self::check_binding(self.lifetime.as_ref())
    }
    fn from_config_bound(
        load: impl FnOnce() -> Result<tokio_postgres::Config>,
        lifetime: Option<crate::service::lifetime::Lease>,
    ) -> Result<Arc<Self>> {
        Self::check_binding(lifetime.as_ref())?;
        let config = load()?;
        let mut client = ::postgres::Config::from(config.clone()).connect(NoTls)?;
        Self::check_binding(lifetime.as_ref())?;
        let locked: bool = client
            .query_one("SELECT pg_try_advisory_lock($1)", &[&OWNER_LOCK])?
            .get(0);
        if !locked {
            return Err(invalid(
                "Database already owned by another Linux/400 runtime",
            ));
        }
        Self::check_binding(lifetime.as_ref())?;
        let database_id = client
            .query_one(
                "SELECT oid::bigint FROM pg_database WHERE datname=current_database()",
                &[],
            )?
            .get(0);
        Self::check_binding(lifetime.as_ref())?;
        let mut transaction = client.transaction()?;
        Self::check_binding(lifetime.as_ref())?;
        transaction.batch_execute(include_str!("catalog.sql"))?;
        Self::check_binding(lifetime.as_ref())?;
        let version: i32 = transaction
            .query_one(
                "SELECT version FROM l400_catalog.version WHERE singleton",
                &[],
            )?
            .get(0);
        if !matches!(version, 1..=CATALOG_VERSION) {
            return Err(invalid("Unsupported catalog version; migration required"));
        }
        if version == 1 {
            Self::check_binding(lifetime.as_ref())?;
            transaction.batch_execute(include_str!("authority.sql"))?;
            Self::check_binding(lifetime.as_ref())?;
        }
        if version <= 2 {
            Self::check_binding(lifetime.as_ref())?;
            transaction.batch_execute(include_str!("catalog_v3.sql"))?;
            Self::check_binding(lifetime.as_ref())?;
        }
        if version <= 3 {
            Self::check_binding(lifetime.as_ref())?;
            transaction.batch_execute(include_str!("catalog_v4.sql"))?;
            Self::check_binding(lifetime.as_ref())?;
        }
        if version <= 4 {
            Self::check_binding(lifetime.as_ref())?;
            transaction.batch_execute(include_str!("catalog_v5.sql"))?;
            Self::check_binding(lifetime.as_ref())?;
        }
        if version <= 5 {
            Self::check_binding(lifetime.as_ref())?;
            transaction.batch_execute(include_str!("catalog_v6.sql"))?;
            Self::check_binding(lifetime.as_ref())?;
        }
        if version <= 6 {
            Self::check_binding(lifetime.as_ref())?;
            transaction.batch_execute(include_str!("catalog_v7.sql"))?;
            Self::check_binding(lifetime.as_ref())?;
        }
        if version <= 7 {
            Self::check_binding(lifetime.as_ref())?;
            transaction.batch_execute(include_str!("catalog_v8.sql"))?;
            Self::check_binding(lifetime.as_ref())?;
        }
        Self::check_binding(lifetime.as_ref())?;
        transaction.commit()?;
        Self::check_binding(lifetime.as_ref()).map_err(|e| {
            invalid(format!(
                "SQL catalog commit completed; final Original validation failed, no replay: {e}"
            ))
        })?;
        let database = Arc::new(Self {
            config,
            administration: Mutex::new(Administration {
                client,
                principals: HashMap::new(),
                database_id,
            }),
            lifetime,
        });
        // Retain SQL scopes and roles. Reopening a connection is not authority
        // to reconcile or delete temporary objects left by another attempt.
        Ok(database)
    }

    pub fn open_job(self: &Arc<Self>, uid: u32, job_id: &str) -> Result<Job> {
        self.open_job_with_authority(crate::service::DataAuthority::standalone(uid, job_id)?)
    }
    pub(crate) fn open_job_with_authority(
        self: &Arc<Self>,
        authority: crate::service::DataAuthority,
    ) -> Result<Job> {
        authority.check_database(self.lifetime.as_ref())?;
        let uid = authority.uid();
        let job_id = authority.job_id().to_string();
        if job_id.len() != 32 || !job_id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(invalid("Invalid job identifier"));
        }
        let (role, principal, password) = {
            let mut admin = self.admin_for(Some(&authority), None)?;
            let principal = format!("l400_{}_u_{uid}", admin.database_id());
            if !admin.principals().contains_key(&uid) {
                if let Some(row) = admin.query_opt("SELECT rolsuper OR rolcreatedb OR rolcreaterole OR rolreplication OR rolbypassrls OR EXISTS(SELECT 1 FROM pg_auth_members WHERE member=r.oid) FROM pg_roles r WHERE rolname=$1", &[&principal])? {
                    if row.get::<_, bool>(0) { return Err(invalid("Existing database role has excessive privileges")); }
                } else {
                    admin.batch_execute(&format!("CREATE ROLE {} NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION NOBYPASSRLS", identifier(&principal)))?;
                }
                admin.batch_execute(&format!("ALTER ROLE {} NOLOGIN; GRANT USAGE ON SCHEMA l400_data,l400_catalog TO {}; GRANT SELECT ON l400_catalog.journal TO {}", identifier(&principal), identifier(&principal), identifier(&principal)))?;
            }
            let groups = crate::identity::account_group_ids(uid)?;
            let previous = admin.principals().get(&uid).cloned();
            if previous.as_ref() != Some(&groups) {
                let database_id = admin.database_id();
                authority::project_principal(
                    &mut admin,
                    uid,
                    &groups,
                    &principal,
                    previous.as_deref(),
                    database_id,
                )?;
                admin.remember_principal(uid, groups)?;
            }
            let role = format!("l400_{}_j_{job_id}", admin.database_id());
            let password = random_secret()?;
            admin.batch_execute(&format!("CREATE ROLE {} LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE INHERIT NOREPLICATION NOBYPASSRLS PASSWORD {}; GRANT {} TO {} WITH INHERIT TRUE, SET FALSE", identifier(&role), literal(&password), identifier(&principal), identifier(&role)))?;
            (role, principal, password)
        };
        let health = crate::data::ResourceHealth::new();
        let mut config = self.config.clone();
        config
            .user(&role)
            .password(&password)
            .options("-c statement_timeout=30000 -c lock_timeout=2000 -c search_path=pg_catalog");
        authority.check_database(self.lifetime.as_ref())?;
        let mut client =
            connection::JobConnection::connect(config, authority.clone(), health.clone())?;
        let backend = client.query_one(
            "SELECT pg_backend_pid(), current_user::regrole::oid::bigint, current_user::text",
            &[],
        )?;
        if backend.get::<_, &str>(2) != role {
            return Err(invalid("Unexpected database job role"));
        }
        let pid = backend.get(0);
        let role_oid = backend.get(1);
        authority.check_database(self.lifetime.as_ref())?;
        Ok(Job {
            client: Some(client),
            uid,
            role,
            role_oid,
            principal,
            job_id,
            pid,
            cursors: HashMap::new(),
            overrides: overrides::Overrides::default(),
            embedded: crate::embedded_sql::Server::default(),
            resource_health: health,
            authority,
            database: self.clone(),
        })
    }
}

pub struct Job {
    client: Option<connection::JobConnection>,
    uid: u32,
    role: String,
    role_oid: i64,
    principal: String,
    job_id: String,
    pid: i32,
    cursors: HashMap<String, records::Cursor>,
    overrides: overrides::Overrides,
    embedded: crate::embedded_sql::Server,
    resource_health: crate::data::ResourceHealth,
    authority: crate::service::DataAuthority,
    // Kept after client/cursors/context/authority, through their actual teardown.
    database: Arc<Database>,
}

impl Job {
    fn admin(&self) -> Result<admin::Borrow<'_>> {
        self.database.admin_for(
            Some(&self.authority),
            Some(
                self.client
                    .as_ref()
                    .ok_or_else(|| invalid("Job connection closed"))?,
            ),
        )
    }
    /// Exactly owned local SQL transport close; no backend/TX/namespace receipt.
    pub fn close(&mut self) -> Result<()> {
        self.client
            .as_ref()
            .ok_or_else(|| invalid("Job connection closed"))?
            .close()
    }
    fn client(&mut self) -> &mut connection::JobConnection {
        self.client.as_mut().expect("job connection closed")
    }
    fn scope(&self, library: &str) -> String {
        if library == "QTEMP" {
            self.job_id.clone()
        } else {
            String::new()
        }
    }
    fn grantee(&self, library: &str) -> &str {
        if library == "QTEMP" {
            &self.role
        } else {
            &self.principal
        }
    }
    fn sql_schema(&self, library: &str) -> Result<String> {
        let library = name(library)?;
        if library == "QTEMP" {
            return Ok(format!("l400_temp_{}", self.job_id));
        }
        if (library.starts_with("PG_") || library.starts_with("L400_"))
            || matches!(
                library.as_str(),
                "L400_CATALOG" | "L400_DATA" | "INFORMATION_SCHEMA" | "PUBLIC"
            )
        {
            return Err(invalid("Reserved database library name"));
        }
        Ok(library.to_ascii_lowercase())
    }

    pub fn transaction_state(&self) -> Result<Option<String>> {
        let mut admin = self.admin()?;
        let row = admin
            .query_opt(
                "SELECT state FROM pg_stat_activity WHERE pid=$1 AND usename::text=$2 AND datname=current_database()",
                &[&self.pid, &self.role],
            )?
            .ok_or_else(|| invalid("Job connection no longer exists"))?;
        let state: String = row.get(0);
        if state.contains("in transaction") {
            Ok(Some(state))
        } else if state == "idle" {
            Ok(None)
        } else {
            Err(invalid(
                "Transaction state active/unknown; autocommit not inferred",
            ))
        }
    }

    pub fn begin(&mut self) -> Result<()> {
        if self.transaction_state()?.is_some() {
            return Err(invalid("Commitment control already active"));
        }
        self.client()
            .batch_execute("BEGIN ISOLATION LEVEL READ COMMITTED")?;
        Ok(())
    }
    pub fn commit(&mut self) -> Result<()> {
        match self.transaction_state()? {
            Some(state) if !state.contains("aborted") => {
                self.client().batch_execute("COMMIT")?;
                Ok(())
            }
            Some(_) => Err(invalid("Transaction failed; ROLLBACK is required")),
            None => Err(invalid("No active transaction")),
        }
    }
    pub fn rollback(&mut self) -> Result<()> {
        if self.transaction_state()?.is_none() {
            return Err(invalid("No active transaction"));
        }
        self.client().batch_execute("ROLLBACK")?;
        Ok(())
    }
    fn require_autocommit(&self) -> Result<()> {
        if self.transaction_state()?.is_some() {
            return Err(invalid(
                "Catalog changes require commitment control to be ended",
            ));
        }
        Ok(())
    }

    pub(crate) fn contains_file(&self, library: &str, file: &str) -> Result<bool> {
        let library = name(library)?;
        Ok(self.admin()?.query_opt("SELECT 1 FROM l400_catalog.objects WHERE scope=$1 AND library=$2 AND name=$3 AND objtype='*FILE'", &[&self.scope(&library), &library, &name(file)?])?.is_some())
    }

    pub fn lookup(&self, library: &str, file: &str) -> Result<FileDefinition> {
        self.find_file(library, file)?
            .ok_or_else(|| invalid("File not found"))
    }

    fn find_file(&self, library: &str, file: &str) -> Result<Option<FileDefinition>> {
        let library = name(library)?;
        let file = name(file)?;
        let mut admin = self.admin()?;
        let Some(row) = admin.query_opt("SELECT * FROM l400_catalog.objects WHERE scope=$1 AND library=$2 AND name=$3 AND objtype='*FILE'", &[&self.scope(&library), &library, &file])? else {
            return Ok(None);
        };
        let definition = FileDefinition::from_row(&row)?;
        let groups = admin
            .principals()
            .get(&self.uid)
            .cloned()
            .unwrap_or_default();
        authority::require(&mut admin, &definition, self.uid, &groups, 1)?;
        Ok(Some(definition))
    }

    pub fn create_pf(
        &mut self,
        library: &str,
        file: &str,
        fields: Vec<Field>,
        keys: Vec<String>,
        unique: bool,
    ) -> Result<()> {
        self.create_pf_source(library, file, fields, keys, unique, None)
    }

    pub(super) fn create_pf_source(
        &mut self,
        library: &str,
        file: &str,
        mut fields: Vec<Field>,
        keys: Vec<String>,
        unique: bool,
        source: Option<&str>,
    ) -> Result<()> {
        self.require_autocommit()?;
        let library = name(library)?;
        let file = name(file)?;
        let sql_schema = self.sql_schema(&library)?;
        if fields.is_empty() || fields.len() > 256 {
            return Err(invalid("PF requires 1–256 fields"));
        }
        let mut seen = std::collections::BTreeSet::new();
        for field in &mut fields {
            field.name = name(&field.name)?;
            if field.name == "RRN" || !seen.insert(field.name.clone()) {
                return Err(invalid("Duplicate or reserved field name"));
            }
            field.kind.sql()?;
        }
        let keys = keys
            .iter()
            .map(|key| name(key))
            .collect::<Result<Vec<_>>>()?;
        if keys.iter().collect::<std::collections::BTreeSet<_>>().len() != keys.len()
            || keys.iter().any(|key| !seen.contains(key))
        {
            return Err(invalid("Unknown key field"));
        }
        if unique && keys.is_empty() {
            return Err(invalid("Unique PF requires key fields"));
        }
        let descending = source_directions(source, &keys)?;
        let mut admin = self.admin()?;
        let mut transaction = admin.transaction()?;
        transaction.batch_execute(&format!(
            "CREATE SCHEMA IF NOT EXISTS {}; GRANT USAGE ON SCHEMA {} TO {}",
            identifier(&sql_schema),
            identifier(&sql_schema),
            identifier(self.grantee(&library))
        ))?;
        let id: i64 = transaction.query_one("INSERT INTO l400_catalog.objects(scope,library,name,attribute,owner_uid,sql_schema,fields_json,keys_json,unique_keys,dds_source,descending_json) VALUES($1,$2,$3,'PF',$4,$5,$6,$7,$8,$9,$10) RETURNING id",
            &[&self.scope(&library), &library, &file, &(self.uid as i64), &sql_schema, &serde_json::to_string(&fields)?, &serde_json::to_string(&keys)?, &unique, &source, &serde_json::to_string(&descending)?])?.get(0);
        transaction.execute(
            "INSERT INTO l400_catalog.members(object_id,name) VALUES($1,$2)",
            &[&id, &FIRST_MEMBER],
        )?;
        create_pf_storage(&mut transaction, id, &fields, &keys, &descending, unique)?;
        install_pf_interface(
            &mut transaction,
            id,
            &sql_schema,
            &file,
            &fields,
            self.grantee(&library),
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn create_lf(
        &mut self,
        library: &str,
        file: &str,
        base: &FileDefinition,
        keys: Vec<String>,
    ) -> Result<()> {
        self.create_lf_source(library, file, base, keys, None)
    }

    pub(super) fn create_lf_source(
        &mut self,
        library: &str,
        file: &str,
        base: &FileDefinition,
        keys: Vec<String>,
        source: Option<&str>,
    ) -> Result<()> {
        self.require_autocommit()?;
        self.check_file(base)?;
        if base.base_id.is_some() {
            return Err(invalid("LF requires a physical file"));
        }
        let library = name(library)?;
        let file = name(file)?;
        let sql_schema = self.sql_schema(&library)?;
        let keys = keys
            .iter()
            .map(|key| name(key))
            .collect::<Result<Vec<_>>>()?;
        if keys.is_empty()
            || keys
                .iter()
                .any(|key| !base.fields.iter().any(|field| &field.name == key))
        {
            return Err(invalid("LF requires valid key fields"));
        }
        let descending = source_directions(source, &keys)?;
        if library != "QTEMP" && base.library == "QTEMP" {
            return Err(invalid("Permanent LF cannot depend on QTEMP"));
        }
        let mut admin = self.admin()?;
        let groups = admin
            .principals()
            .get(&self.uid)
            .cloned()
            .unwrap_or_default();
        authority::require(&mut admin, base, self.uid, &groups, 1)?;
        let mut transaction = admin.transaction()?;
        let id: i64 = transaction.query_one("INSERT INTO l400_catalog.objects(scope,library,name,attribute,owner_uid,sql_schema,fields_json,keys_json,base_id,dds_source,descending_json) VALUES($1,$2,$3,'LF',$4,$5,$6,$7,$8,$9,$10) RETURNING id",
            &[&self.scope(&library), &library, &file, &(self.uid as i64), &sql_schema, &serde_json::to_string(&base.fields)?, &serde_json::to_string(&keys)?, &base.id, &source, &serde_json::to_string(&descending)?])?.get(0);
        transaction.batch_execute(&format!(
            "CREATE SCHEMA IF NOT EXISTS {}",
            identifier(&sql_schema)
        ))?;
        install_lf_interface(
            &mut transaction,
            id,
            base,
            &sql_schema,
            &file,
            &keys,
            &descending,
        )?;
        transaction.batch_execute(&format!(
            "GRANT USAGE ON SCHEMA {} TO {}; GRANT SELECT ON {}.{} TO {}",
            identifier(&sql_schema),
            identifier(self.grantee(&library)),
            identifier(&sql_schema),
            identifier(&file.to_ascii_lowercase()),
            identifier(self.grantee(&library))
        ))?;
        transaction.commit()?;
        Ok(())
    }

    pub fn add_member(&mut self, file: &FileDefinition, member: &str) -> Result<()> {
        self.require_autocommit()?;
        self.check_authority(file, 3)?;
        if file.base_id.is_some() {
            return Err(invalid("Member creation requires PF"));
        }
        let member = name(member)?;
        let mut admin = self.admin()?;
        let groups = admin
            .principals()
            .get(&self.uid)
            .cloned()
            .unwrap_or_default();
        authority::require(&mut admin, file, self.uid, &groups, 3)?;
        admin.execute(
            "INSERT INTO l400_catalog.members(object_id,name) VALUES($1,$2)",
            &[&file.id, &member],
        )?;
        Ok(())
    }

    pub fn write_record(
        &mut self,
        file: &FileDefinition,
        member: &str,
        values: &Values,
        rrn: Option<i64>,
    ) -> Result<i64> {
        self.write_record_checked(file, member, values, rrn, None, std::convert::identity)
    }

    fn write_record_checked(
        &mut self,
        file: &FileDefinition,
        member: &str,
        values: &Values,
        rrn: Option<i64>,
        revision: Option<&str>,
        invalid_text: fn(Error) -> Error,
    ) -> Result<i64> {
        self.check_authority(file, 2)?;
        if file.base_id.is_some() {
            return Err(invalid_text(invalid("Writes require a PF")));
        }
        let member = name(member)?;
        if values.is_empty()
            || values
                .keys()
                .any(|key| !file.fields.iter().any(|field| &field.name == key))
        {
            return Err(invalid_text(invalid("Unknown or missing record fields")));
        }
        let mut parameters: Vec<&(dyn ToSql + Sync)> = vec![&member];
        let mut columns = Vec::new();
        let mut expressions = Vec::new();
        for (key, value) in values {
            let field = file
                .fields
                .iter()
                .find(|field| &field.name == key)
                .ok_or_else(|| invalid("Unknown field"))?;
            field.kind.validate_text(value).map_err(invalid_text)?;
            parameters.push(value);
            columns.push(identifier(&field.name.to_ascii_lowercase()));
            // Bind text, then let the server perform the exact typed conversion.
            expressions.push(format!(
                "${}::text::{}",
                parameters.len(),
                field.kind.sql()?
            ));
        }
        let sql = if let Some(ref rrn) = rrn {
            parameters.push(rrn);
            let position = parameters.len();
            let guard = if let Some(ref expected) = revision {
                parameters.push(expected);
                format!(" AND ({})=${}", row_revision(file.id), parameters.len())
            } else {
                String::new()
            };
            format!(
                "UPDATE {} SET {} WHERE _member=$1 AND _rrn=${position}{guard} RETURNING _rrn",
                table(file.id),
                columns
                    .iter()
                    .zip(&expressions)
                    .map(|(column, expression)| format!("{column}={expression}"))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        } else {
            if revision.is_some() {
                return Err(invalid_text(invalid("REVISION requires RRN")));
            }
            format!(
                "INSERT INTO {}(_member,{}) VALUES($1,{}) RETURNING _rrn",
                table(file.id),
                columns.join(","),
                expressions.join(",")
            )
        };
        let row = self.client().query_opt(&sql, &parameters)?.ok_or_else(|| {
            if revision.is_some() {
                // The UPDATE actually ran and matched zero rows. It was
                // neither a pre-dispatch refusal nor a transport failure.
                Error::EmbeddedSql(crate::embedded_sql::wire::Fault {
                    state: Some("02000".into()),
                    origin: "Session".into(),
                    effect: "Completed".into(),
                    message: "Record changed or removed. Refresh before editing.".into(),
                })
            } else {
                invalid("Record not found")
            }
        })?;
        Ok(row.get(0))
    }

    pub fn read_records(
        &mut self,
        file: &FileDefinition,
        member: &str,
        lock: bool,
    ) -> Result<ResultTable> {
        self.select_records(file, member, lock, false)
    }

    fn select_records(
        &mut self,
        file: &FileDefinition,
        member: &str,
        lock: bool,
        edit: bool,
    ) -> Result<ResultTable> {
        if !self.has_member(file, member)? {
            // No row query, SELECT FOR UPDATE or other job effect was sent.
            return Err(Error::EmbeddedSql(crate::embedded_sql::wire::Fault::local(
                "42704",
                "Member not found",
            )));
        }
        if lock {
            self.check_authority(file, 2)?;
        }
        if lock && self.transaction_state()?.is_none() {
            // The record query has not been sent. Report the same local
            // transaction state as the SQL adapter and keep this job usable.
            return Err(Error::EmbeddedSql(crate::embedded_sql::wire::Fault::local(
                "25P01",
                "Start commitment control for locks",
            )));
        }
        let member = name(member)?;
        let mut projection = file
            .fields
            .iter()
            .map(|field| {
                field.kind.projection(&format!(
                    "r.{}",
                    identifier(&field.name.to_ascii_lowercase())
                ))
            })
            .collect::<Vec<_>>()
            .join(",");
        if edit {
            projection.push(',');
            if file.base_id.is_some() {
                projection.push_str("NULL::text");
            } else {
                projection.push_str(&row_revision(file.id));
            }
        }
        let mut order = key_order(&file.keys, &file.descending, "r.", false);
        order.push("_rrn".into());
        let rows = self.client().query(
            &format!(
                "SELECT _rrn,{projection} FROM {} AS r WHERE _member=$1 ORDER BY {} LIMIT 1001 {}",
                table(file.physical_id()),
                order.join(","),
                if lock { "FOR UPDATE" } else { "" }
            ),
            &[&member],
        )?;
        let mut columns = vec!["RRN".into()];
        columns.extend(file.fields.iter().map(|field| field.name.clone()));
        if edit {
            columns.push("*REVISION".into());
        }
        let rows = rows
            .into_iter()
            .map(|row| {
                let mut values = vec![Some(row.get::<_, i64>(0).to_string())];
                values.extend((1..columns.len()).map(|index| row.get::<_, Option<String>>(index)));
                values
            })
            .collect();
        Ok(ResultTable { columns, rows })
    }

    pub fn clear_member(&mut self, file: &FileDefinition, member: &str) -> Result<u64> {
        self.check_member(file, member)?;
        self.check_authority(file, 3)?;
        if file.base_id.is_some() {
            return Err(invalid("Clear requires PF"));
        }
        self.client().execute(
            &format!("DELETE FROM {} WHERE _member=$1", table(file.id)),
            &[&name(member)?],
        )
    }

    fn check_file(&self, file: &FileDefinition) -> Result<()> {
        if self.lookup(&file.library, &file.name)?.id != file.id {
            return Err(invalid("File handle belongs to another job or object"));
        }
        Ok(())
    }

    fn check_member(&self, file: &FileDefinition, member: &str) -> Result<()> {
        if !self.has_member(file, member)? {
            return Err(invalid("Member not found"));
        }
        Ok(())
    }

    fn has_member(&self, file: &FileDefinition, member: &str) -> Result<bool> {
        self.check_file(file)?;
        Ok(self
            .admin()?
            .query_opt(
                "SELECT 1 FROM l400_catalog.members WHERE object_id=$1 AND name=$2",
                &[&file.physical_id(), &name(member)?],
            )?
            .is_some())
    }

    pub fn sql(&mut self, statement: &str, library: &str) -> Result<CommandOutput> {
        // An aborted transaction must still accept SQL ROLLBACK. Do not issue
        // an implicit SET first: PostgreSQL rejects it in an aborted block.
        if !self
            .transaction_state()?
            .is_some_and(|state| state.contains("aborted"))
        {
            let schema = self.sql_schema(library)?;
            self.client().query_one(
                "SELECT set_config('search_path',$1,false)",
                &[&format!("{},pg_catalog", identifier(&schema))],
            )?;
        }
        self.client().sql(statement)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // Local transport teardown only. Drop cannot acknowledge backend exit,
        // rollback, SQL namespace retirement or delivery. Preserve SQL objects,
        // journal and roles for an explicit future recovery contract.
        drop(self.client.take());
    }
}

#[cfg(test)]
mod config_tests {
    use super::*;
    use std::io::{Seek, Write};
    use std::os::fd::OwnedFd;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn private_pipe_uses_the_same_bounded_unix_only_parser() {
        let (reader, mut writer) = std::io::pipe().unwrap();
        writer
            .write_all(b"host=/probe user=admin dbname=test")
            .unwrap();
        drop(writer);
        let config = load_pipe_config(File::from(OwnedFd::from(reader))).unwrap();
        assert_eq!(config.get_dbname(), Some("test"));
        assert!(parse_config(&b"host=localhost user=admin dbname=test"[..]).is_err());
        assert!(parse_config(&b"host=/probe user=admin"[..]).is_err());
        assert!(parse_config(&b"host=/probe dbname=test"[..]).is_err());
        let oversized = format!("host=/probe user=admin dbname=test{}", " ".repeat(65536));
        assert!(parse_config(oversized.as_bytes()).is_err());
    }

    #[test]
    fn configuration_pipe_cannot_be_replaced_by_a_file_or_shared_fifo() {
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(b"host=/probe user=admin dbname=test")
            .unwrap();
        file.rewind().unwrap();
        assert!(load_pipe_config(file).is_err());
        let (reader, mut writer) = std::io::pipe().unwrap();
        writer
            .write_all(b"host=/probe user=admin dbname=test")
            .unwrap();
        drop(writer);
        let pipe = File::from(OwnedFd::from(reader));
        pipe.set_permissions(std::fs::Permissions::from_mode(0o640))
            .unwrap();
        assert!(load_pipe_config(pipe).is_err());
    }
}
