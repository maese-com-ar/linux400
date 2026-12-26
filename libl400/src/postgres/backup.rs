//! A PostgreSQL component snapshot, not a filesystem checkpoint or replay API.
use super::*;
use ::postgres::GenericClient;
use sha2::{Digest, Sha256};
use std::io::{Seek, SeekFrom, Write};
#[cfg(test)]
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::time::Instant;

const FORMAT: u32 = 1;
const SUPPORTED_MAJORS: &[u32] = &[18, 19];
const MAX_MANIFEST: usize = 4 * 1024 * 1024;
const MAX_BYTES: u64 = 64 * 1024 * 1024 * 1024;

#[derive(Clone, Copy)]
pub struct Limits {
    pub seconds: u64,
    pub max_bytes: u64,
}
impl Limits {
    fn validate(self) -> Result<Self> {
        if !(1..=3600).contains(&self.seconds) || !(1..=MAX_BYTES).contains(&self.max_bytes) {
            return Err(invalid(
                "Backup limits require 1..3600 seconds and 1..64 GiB bytes",
            ));
        }
        Ok(self)
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct User {
    uid: u32,
    name: Option<String>,
    groups: Vec<u32>,
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Identity {
    boot: String,
    namespace: String,
    uid_map: String,
    gid_map: String,
    users: Vec<User>,
    groups: Vec<(u32, Option<String>)>,
}
impl Identity {
    /// Recheck every account of an already authorized library operation.
    /// The service may be recovering a durable SQL decision after a new IPL.
    pub(crate) fn same_accounts(&self) -> Result<bool> {
        let users: Vec<_> = self.users.iter().map(|user| user.uid).collect();
        let groups: Vec<_> = self.groups.iter().map(|(gid, _)| *gid).collect();
        Ok(self.matches_for_save(&identity(&users, &groups)?, true))
    }

    /// Rebind a single private account pair in a selective save. The caller
    /// subsequently compares the whole result to a fresh NSS observation.
    /// Never use this for a cold catalog or a PostgreSQL cluster archive.
    pub(crate) fn rebind_private_pair(&mut self, profile: &str, old: u32, new: u32) -> Result<()> {
        let invalid_pair = || invalid("Identity is not an isolated user and private group");
        let expected = profile.to_ascii_lowercase();
        if old == new
            || !self.users.windows(2).all(|w| w[0].uid < w[1].uid)
            || !self.groups.windows(2).all(|w| w[0].0 < w[1].0)
            || self.users.iter().any(|u| {
                u.uid == new || u.groups.contains(&new) || (u.uid != old && u.groups.contains(&old))
            })
            || self.groups.iter().any(|g| g.0 == new)
        {
            return Err(invalid_pair());
        }
        let user = self
            .users
            .iter_mut()
            .find(|u| u.uid == old)
            .ok_or_else(invalid_pair)?;
        let group = self
            .groups
            .iter_mut()
            .find(|g| g.0 == old)
            .ok_or_else(invalid_pair)?;
        if user.name.as_ref() != Some(&expected)
            || group.1.as_ref() != Some(&expected)
            || !user.groups.windows(2).all(|w| w[0] < w[1])
        {
            return Err(invalid_pair());
        }
        let private = user
            .groups
            .iter_mut()
            .find(|id| **id == old)
            .ok_or_else(invalid_pair)?;
        *private = new;
        user.uid = new;
        group.0 = new;
        user.groups.sort_unstable();
        self.users.sort_unstable_by_key(|u| u.uid);
        self.groups.sort_unstable_by_key(|g| g.0);
        Ok(())
    }

    /// Only an explicitly requested interactive recovery may rebind the
    /// volatile boot ID. Numeric maps, namespace and every NSS subject must
    /// still match. Offline formats retain their strict equality check.
    pub(crate) fn matches_for_save(&self, live: &Self, revalidate: bool) -> bool {
        let valid_boot = |value: &str| {
            value.len() == 37
                && value.ends_with('\n')
                && value.as_bytes()[..36].iter().enumerate().all(|(i, c)| {
                    if matches!(i, 8 | 13 | 18 | 23) {
                        *c == b'-'
                    } else {
                        c.is_ascii_hexdigit()
                    }
                })
        };
        self == live
            || revalidate
                && valid_boot(&self.boot)
                && valid_boot(&live.boot)
                && self.namespace == live.namespace
                && self.uid_map == live.uid_map
                && self.gid_map == live.gid_map
                && self.users == live.users
                && self.groups == live.groups
    }
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
struct Definition {
    kind: String,
    name: String,
    definition: String,
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Table {
    schema: String,
    name: String,
    rows: i64,
    sha256: String,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    format: u32,
    catalog: i32,
    server_major: u32,
    source_database: String,
    snapshot: String,
    archive_bytes: u64,
    archive_sha256: String,
    identity: Identity,
    structure: Vec<Definition>,
    tables: Vec<Table>,
}

fn private_file(path: &Path) -> Result<File> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o077 != 0 {
        return Err(invalid(
            "Backup/config files must be private regular files owned by the operator",
        ));
    }
    Ok(file)
}
fn private_dir(path: &Path) -> Result<()> {
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.is_dir() || meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o077 != 0 {
        return Err(invalid(
            "Backup directory must be private and owned by the operator",
        ));
    }
    Ok(())
}
fn create_file(path: &Path) -> Result<File> {
    Ok(std::fs::OpenOptions::new()
        .write(true)
        .read(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?)
}
fn sha(file: &mut File) -> Result<String> {
    file.seek(SeekFrom::Start(0))?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let size = file.read(&mut buffer)?;
        if size == 0 {
            break;
        }
        hash.update(&buffer[..size]);
    }
    Ok(hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}
pub(crate) fn identity(uids: &[u32], gids: &[u32]) -> Result<Identity> {
    if uids.len() > 4096 || gids.len() > 4096 {
        return Err(invalid("Backup identity inventory exceeds4096 subjects"));
    }
    let mut all_groups = gids.to_vec();
    let mut users = Vec::new();
    for &uid in uids {
        let name = crate::identity::user_name(uid)?;
        let mut groups = if name.is_some() {
            crate::identity::account_group_ids(uid)?
        } else {
            vec![]
        };
        groups.sort_unstable();
        groups.dedup();
        all_groups.extend(&groups);
        if all_groups.len() > 65536 {
            return Err(invalid("Backup group observations exceed limit"));
        }
        users.push(User { uid, name, groups });
    }
    all_groups.sort_unstable();
    all_groups.dedup();
    Ok(Identity {
        boot: std::fs::read_to_string("/proc/sys/kernel/random/boot_id")?,
        namespace: std::fs::read_link("/proc/self/ns/user")?
            .to_string_lossy()
            .into_owned(),
        uid_map: std::fs::read_to_string("/proc/self/uid_map")?,
        gid_map: std::fs::read_to_string("/proc/self/gid_map")?,
        users,
        groups: all_groups
            .into_iter()
            .map(|gid| Ok((gid, crate::identity::group_name(gid)?)))
            .collect::<Result<_>>()?,
    })
}
fn config(path: &Path) -> Result<tokio_postgres::Config> {
    private_file(path)?;
    let config = load_config(path)?;
    let simple = |s: &str| {
        !s.is_empty()
            && s.len() <= 63
            && s.bytes()
                .enumerate()
                .all(|(i, c)| c.is_ascii_alphabetic() || c == b'_' || (i > 0 && c.is_ascii_digit()))
    };
    if config.get_hosts().len() != 1
        || !config.get_hostaddrs().is_empty()
        || config.get_ports().len() > 1
        || !simple(config.get_dbname().unwrap_or(""))
        || !simple(config.get_user().unwrap_or(""))
        || !matches!(&config.get_hosts()[0],::postgres::config::Host::Unix(path) if path.is_absolute())
    {
        return Err(invalid(
            "Backup requires one absolute Unix socket and simple explicit user/database names",
        ));
    }
    Ok(config)
}
fn connection(config: &tokio_postgres::Config) -> Result<Client> {
    let mut client = ::postgres::Config::from(config.clone()).connect(NoTls)?;
    if !client
        .query_one(
            "SELECT rolsuper FROM pg_roles WHERE rolname=current_user",
            &[],
        )?
        .get::<_, bool>(0)
    {
        return Err(invalid(
            "This backup format requires the configured local database administrator",
        ));
    }
    Ok(client)
}
fn major(client: &mut Client) -> Result<u32> {
    let version: String = client.query_one("SHOW server_version_num", &[])?.get(0);
    let major = version
        .parse::<u32>()
        .map_err(|_| invalid("Invalid server version"))?
        / 10000;
    if !SUPPORTED_MAJORS.contains(&major) {
        return Err(invalid("This backup format supports PostgreSQL 18 and 19"));
    }
    Ok(major)
}
fn session(tx: &mut ::postgres::Transaction<'_>) -> Result<()> {
    tx.batch_execute("SET LOCAL search_path=pg_catalog; SET LOCAL TimeZone='UTC'; SET LOCAL DateStyle='ISO,YMD'; SET LOCAL extra_float_digits=3; SET LOCAL bytea_output='hex'; SET LOCAL intervalstyle='postgres'; SET LOCAL statement_timeout=30000; SET LOCAL lock_timeout=5000")?;
    Ok(())
}
fn catalog_identity(tx: &mut ::postgres::Transaction<'_>, catalog: i32) -> Result<Identity> {
    let mut uids = Vec::new();
    for row in tx.query(
        "SELECT owner_uid FROM l400_catalog.objects
         UNION SELECT subject_id FROM l400_catalog.authorities WHERE kind='USER'",
        &[],
    )? {
        uids.push(
            u32::try_from(row.get::<_, i64>(0)).map_err(|_| invalid("Invalid authority UID"))?,
        );
    }
    if catalog == 8 {
        for row in tx.query(
            "SELECT DISTINCT uid, profile FROM l400_catalog.list_users
             UNION SELECT owner_uid, NULL FROM l400_catalog.authorization_lists",
            &[],
        )? {
            let uid = u32::try_from(row.get::<_, i64>(0))
                .map_err(|_| invalid("Invalid database list UID"))?;
            if let Some(profile) = row.get::<_, Option<String>>(1)
                && !crate::identity::user_name(uid)?
                    .is_some_and(|name| name.to_ascii_uppercase() == profile)
            {
                return Err(invalid("Stale authorization list profile and UID"));
            }
            uids.push(uid);
        }
    }
    uids.push(unsafe { libc::geteuid() });
    uids.sort_unstable();
    uids.dedup();
    let gids = tx
        .query(
            "SELECT DISTINCT subject_id FROM l400_catalog.authorities
         WHERE kind='GROUP' ORDER BY subject_id",
            &[],
        )?
        .iter()
        .map(|r| u32::try_from(r.get::<_, i64>(0)).map_err(|_| invalid("Invalid authority GID")))
        .collect::<Result<Vec<_>>>()?;
    identity(&uids, &gids)
}

fn structure(tx: &mut ::postgres::Transaction<'_>) -> Result<Vec<Definition>> {
    if extra_state(tx)? {
        return Err(invalid(
            "Unsupported replication, foreign-server or default-privilege metadata",
        ));
    }
    let schemas:Vec<String>=tx.query("SELECT nspname FROM pg_namespace WHERE nspname !~ '^pg_' AND nspname<>'information_schema' ORDER BY nspname",&[])?.iter().map(|r|r.get(0)).collect();
    let mut allowed = vec![
        "public".to_string(),
        "l400_catalog".into(),
        "l400_data".into(),
    ];
    allowed.extend(
        tx.query("SELECT DISTINCT sql_schema FROM l400_catalog.objects", &[])?
            .iter()
            .map(|r| r.get::<_, String>(0)),
    );
    if schemas.iter().any(|s| !allowed.contains(s)) || tx.query_one("SELECT EXISTS(SELECT 1 FROM pg_extension WHERE extname<>'plpgsql') OR EXISTS(SELECT 1 FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname !~ '^pg_' AND n.nspname<>'information_schema' AND (n.nspname='public' OR c.relkind NOT IN ('r','v','S','i') OR c.relpersistence<>'p' OR c.reltablespace<>0)) OR EXISTS(SELECT 1 FROM pg_proc p JOIN pg_namespace n ON n.oid=p.pronamespace WHERE n.nspname !~ '^pg_' AND n.nspname<>'information_schema' AND (n.nspname<>'l400_catalog' OR p.proname NOT IN ('assign_rrn','capture_record')))",&[])?.get::<_,bool>(0) {
        return Err(invalid("Database contains unsupported schemas, relations, extensions, functions or tablespaces"));
    }
    let mut out = schemas
        .into_iter()
        .map(|name| Definition {
            kind: "schema".into(),
            name,
            definition: String::new(),
        })
        .collect::<Vec<_>>();
    let queries = [
        (
            "relation",
            "SELECT n.nspname||'.'||c.relname,c.relkind::text||':'||coalesce(c.reloptions::text,'')||':'||c.relrowsecurity::text||':'||c.relforcerowsecurity::text FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname !~ '^pg_' AND n.nspname<>'information_schema'",
        ),
        (
            "column",
            "SELECT n.nspname||'.'||c.relname||'.'||a.attnum::text,a.attname||':'||format_type(a.atttypid,a.atttypmod)||':'||a.attnotnull::text||':'||a.attidentity::text||':'||a.attgenerated::text||':'||coalesce(pg_get_expr(d.adbin,d.adrelid),'') FROM pg_attribute a JOIN pg_class c ON c.oid=a.attrelid JOIN pg_namespace n ON n.oid=c.relnamespace LEFT JOIN pg_attrdef d ON d.adrelid=c.oid AND d.adnum=a.attnum WHERE a.attnum>0 AND NOT a.attisdropped AND c.relkind IN ('r','v') AND n.nspname !~ '^pg_' AND n.nspname<>'information_schema'",
        ),
        (
            "constraint",
            "SELECT n.nspname||'.'||c.relname||'.'||k.conname,pg_get_constraintdef(k.oid,true) FROM pg_constraint k JOIN pg_class c ON c.oid=k.conrelid JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname !~ '^pg_' AND n.nspname<>'information_schema'",
        ),
        (
            "index",
            "SELECT n.nspname||'.'||c.relname,pg_get_indexdef(c.oid) FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE c.relkind='i' AND n.nspname !~ '^pg_'",
        ),
        (
            "view",
            "SELECT n.nspname||'.'||c.relname,pg_get_viewdef(c.oid,true) FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE c.relkind='v' AND n.nspname !~ '^pg_' AND n.nspname<>'information_schema'",
        ),
        (
            "trigger",
            "SELECT n.nspname||'.'||c.relname||'.'||t.tgname,pg_get_triggerdef(t.oid,true)||':'||t.tgenabled::text FROM pg_trigger t JOIN pg_class c ON c.oid=t.tgrelid JOIN pg_namespace n ON n.oid=c.relnamespace WHERE NOT t.tgisinternal AND n.nspname !~ '^pg_'",
        ),
        (
            "function",
            "SELECT n.nspname||'.'||p.proname,pg_get_functiondef(p.oid) FROM pg_proc p JOIN pg_namespace n ON n.oid=p.pronamespace WHERE n.nspname !~ '^pg_' AND n.nspname<>'information_schema'",
        ),
        (
            "policy",
            "SELECT n.nspname||'.'||c.relname||'.'||p.polname,p.polcmd::text||':'||p.polpermissive::text||':'||p.polroles::text||':'||coalesce(pg_get_expr(p.polqual,p.polrelid),'')||':'||coalesce(pg_get_expr(p.polwithcheck,p.polrelid),'') FROM pg_policy p JOIN pg_class c ON c.oid=p.polrelid JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname !~ '^pg_'",
        ),
        (
            "sequence",
            "SELECT n.nspname||'.'||c.relname,s.seqstart::text||':'||s.seqincrement::text||':'||s.seqmin::text||':'||s.seqmax::text||':'||s.seqcache::text||':'||s.seqcycle::text FROM pg_sequence s JOIN pg_class c ON c.oid=s.seqrelid JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname !~ '^pg_'",
        ),
    ];
    for (kind, query) in queries {
        for row in tx.query(query, &[])? {
            out.push(Definition {
                kind: kind.into(),
                name: row.get(0),
                definition: row.get(1),
            });
        }
        if out.len() > 16384 || serde_json::to_vec(&out)?.len() > MAX_MANIFEST / 2 {
            return Err(invalid("Backup structural inventory exceeds limit"));
        }
    }
    out.sort();
    Ok(out)
}
fn extra_state(client: &mut impl GenericClient) -> Result<bool> {
    Ok(client.query_one("SELECT EXISTS(SELECT 1 FROM pg_publication) OR EXISTS(SELECT 1 FROM pg_subscription WHERE subdbid=(SELECT oid FROM pg_database WHERE datname=current_database())) OR EXISTS(SELECT 1 FROM pg_foreign_server) OR EXISTS(SELECT 1 FROM pg_default_acl)",&[])?.get(0))
}
fn tables(tx: &mut ::postgres::Transaction<'_>, max: u64) -> Result<Vec<Table>> {
    let relations=tx.query("SELECT n.nspname,c.relname FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE c.relkind='r' AND n.nspname !~ '^pg_' AND n.nspname<>'information_schema' ORDER BY n.nspname,c.relname",&[])?;
    if relations.len() > 4096 {
        return Err(invalid("Backup table inventory exceeds4096"));
    }
    let mut used = 0u64;
    let mut out = vec![];
    for relation in relations {
        let schema: String = relation.get(0);
        let name: String = relation.get(1);
        let qualified = format!("{}.{}", identifier(&schema), identifier(&name));
        let rows: i64 = tx
            .query_one(&format!("SELECT count(*) FROM {qualified}"), &[])?
            .get(0);
        let mut stream=tx.copy_out(&format!("COPY (SELECT row_to_json(t)::text AS row FROM {qualified} t ORDER BY row_to_json(t)::text COLLATE \"C\") TO STDOUT"))?;
        let mut hash = Sha256::new();
        let mut buffer = [0u8; 65536];
        loop {
            let size = stream.read(&mut buffer)?;
            if size == 0 {
                break;
            }
            used = used.saturating_add(size as u64);
            if used > max {
                return Err(invalid("Backup logical contents exceed byte limit"));
            }
            hash.update(&buffer[..size]);
        }
        out.push(Table {
            schema,
            name,
            rows,
            sha256: hash
                .finalize()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        });
    }
    Ok(out)
}
fn sequences(tx: &mut ::postgres::Transaction<'_>) -> Result<()> {
    let rows=tx.query("SELECT sn.nspname,s.relname,tn.nspname,t.relname,a.attname,q.seqincrement,q.seqcycle FROM pg_class s JOIN pg_namespace sn ON sn.oid=s.relnamespace JOIN pg_sequence q ON q.seqrelid=s.oid LEFT JOIN pg_depend d ON d.classid='pg_class'::regclass AND d.objid=s.oid AND d.deptype IN ('a','i') LEFT JOIN pg_class t ON t.oid=d.refobjid LEFT JOIN pg_namespace tn ON tn.oid=t.relnamespace LEFT JOIN pg_attribute a ON a.attrelid=t.oid AND a.attnum=d.refobjsubid WHERE s.relkind='S' AND sn.nspname !~ '^pg_'",&[])?;
    for row in rows {
        let schema: String = row.get(0);
        let sequence: String = row.get(1);
        let table_schema: Option<String> = row.get(2);
        let table: Option<String> = row.get(3);
        let column: Option<String> = row.get(4);
        let (Some(ts), Some(table), Some(column)) = (table_schema, table, column) else {
            return Err(invalid("Unowned sequence is unsupported"));
        };
        let increment: i64 = row.get(5);
        if increment <= 0 || row.get::<_, bool>(6) {
            return Err(invalid("Non-increasing/cycling sequence is unsupported"));
        }
        let state = tx.query_one(
            &format!(
                "SELECT last_value,is_called FROM {}.{}",
                identifier(&schema),
                identifier(&sequence)
            ),
            &[],
        )?;
        let last: i64 = state.get(0);
        let next = if state.get::<_, bool>(1) {
            last.checked_add(increment)
        } else {
            Some(last)
        };
        let maximum: Option<i64> = tx
            .query_one(
                &format!(
                    "SELECT max({}) FROM {}.{}",
                    identifier(&column),
                    identifier(&ts),
                    identifier(&table)
                ),
                &[],
            )?
            .get(0);
        if next.is_none() || maximum.is_some_and(|max| next.is_some_and(|n| n <= max)) {
            return Err(invalid(
                "Sequence may reuse a captured identity or is exhausted",
            ));
        }
    }
    Ok(())
}
fn pgpass(config: &tokio_postgres::Config, path: &Path) -> Result<()> {
    let password = std::str::from_utf8(config.get_password().unwrap_or(&[]))
        .map_err(|_| invalid("PG password must be UTF-8"))?;
    let escape = |s: &str| s.replace('\\', "\\\\").replace(':', "\\:");
    if password.contains(['\n', '\r', '\0']) {
        return Err(invalid("PG password contains unsupported line controls"));
    }
    let mut file = create_file(path)?;
    writeln!(
        file,
        "*:*:{}:{}:{}",
        escape(config.get_dbname().unwrap()),
        escape(config.get_user().unwrap()),
        escape(password)
    )?;
    file.sync_all()?;
    Ok(())
}
fn tool(program: &Path, config: &tokio_postgres::Config, pass: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .env("LANG", "C.UTF-8")
        .env("PGUSER", config.get_user().unwrap())
        .env("PGDATABASE", config.get_dbname().unwrap())
        .env(
            "PGPORT",
            config
                .get_ports()
                .first()
                .copied()
                .unwrap_or(5432)
                .to_string(),
        )
        .env("PGPASSFILE", pass)
        .env("PGCLIENTENCODING", "UTF8")
        .env("PGCONNECT_TIMEOUT", "5")
        .env("PGSSLMODE", "disable");
    if let ::postgres::config::Host::Unix(host) = &config.get_hosts()[0] {
        cmd.env("PGHOST", host);
    }
    cmd
}
struct Child(std::process::Child);
impl Drop for Child {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
fn run(cmd: &mut Command, stdout: &File, stderr: &mut File, limits: Limits) -> Result<()> {
    cmd.stdout(Stdio::from(stdout.try_clone()?))
        .stderr(Stdio::from(stderr.try_clone()?));
    let mut child = Child(cmd.spawn()?);
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.0.try_wait()? {
            break status;
        }
        if start.elapsed().as_secs() >= limits.seconds
            || stdout.metadata()?.len() > limits.max_bytes
            || stderr.metadata()?.len() > 65536
        {
            return Err(invalid(
                "PostgreSQL tool exceeded time/output limit; inspect a restore target before retrying",
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    if !status.success() {
        stderr.seek(SeekFrom::Start(0))?;
        let mut detail = String::new();
        stderr.take(4096).read_to_string(&mut detail)?;
        return Err(invalid(format!(
            "PostgreSQL tool failed: {}",
            detail.trim()
        )));
    }
    if stdout.metadata()?.len() > limits.max_bytes {
        return Err(invalid("PostgreSQL tool output exceeds byte limit"));
    }
    Ok(())
}
fn matches_tool_version(text: &str, tool: &str, major: u32) -> bool {
    let mut parts = text.split_whitespace();
    if parts.next() != Some(tool) || parts.next() != Some("(PostgreSQL)") {
        return false;
    }
    // Read the product version, never a distribution version in a suffix.
    parts
        .next()
        .and_then(|v| v.split_once('.'))
        .is_some_and(|(m, patch)| {
            m == major.to_string() && !patch.is_empty() && patch.bytes().all(|b| b.is_ascii_digit())
        })
}

fn tool_version(
    program: &Path,
    config: &tokio_postgres::Config,
    dir: &Path,
    name: &str,
    major: u32,
) -> Result<()> {
    let output = tempfile::tempfile_in(dir)?;
    let mut error = tempfile::tempfile_in(dir)?;
    run(
        tool(program, config, &dir.join("password")).arg("--version"),
        &output,
        &mut error,
        Limits {
            seconds: 30,
            max_bytes: 4096,
        },
    )?;
    let mut output = output;
    output.seek(SeekFrom::Start(0))?;
    let mut text = String::new();
    output.read_to_string(&mut text)?;
    if !matches_tool_version(&text, name, major) {
        return Err(invalid(format!(
            "Matching PostgreSQL {major} {name} required"
        )));
    }
    Ok(())
}
pub fn capture(
    config_path: &Path,
    output: &Path,
    pg_dump: &Path,
    limits: Limits,
) -> Result<Manifest> {
    let limits = limits.validate()?;
    let config = config(config_path)?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| invalid("Absolute backup output required"))?;
    if !output.is_absolute() {
        return Err(invalid("Absolute backup output required"));
    }
    private_dir(parent)?;
    if output.symlink_metadata().is_ok() {
        return Err(invalid("Backup output already exists; no replacement"));
    }
    let stage = crate::component_backup::private_stage()
        .prefix(".l400-pg-backup-")
        .tempdir_in(parent)?;
    pgpass(&config, &stage.path().join("password"))?;
    let mut client = connection(&config)?;
    let server_major = major(&mut client)?;
    tool_version(pg_dump, &config, stage.path(), "pg_dump", server_major)?;
    let mut tx = client
        .build_transaction()
        .isolation_level(::postgres::IsolationLevel::RepeatableRead)
        .read_only(true)
        .start()?;
    session(&mut tx)?;
    let catalog: i32 = tx
        .query_one(
            "SELECT version FROM l400_catalog.version WHERE singleton",
            &[],
        )?
        .get(0);
    if !matches!(catalog, 7 | 8) {
        return Err(invalid(
            "Backup requires catalog 7 or 8 without implicit migration",
        ));
    }
    let snapshot: String = tx.query_one("SELECT pg_export_snapshot()", &[])?.get(0);
    println!("PostgreSQL snapshot captured");
    std::io::stdout().flush()?;
    let structure = structure(&mut tx)?;
    sequences(&mut tx)?;
    let identity = catalog_identity(&mut tx, catalog)?;
    let tables = tables(&mut tx, limits.max_bytes)?;
    let mut archive = create_file(&stage.path().join("database.dump"))?;
    let mut error = tempfile::tempfile_in(stage.path())?;
    run(
        tool(pg_dump, &config, &stage.path().join("password"))
            .args([
                "--format=custom",
                "--no-owner",
                "--no-acl",
                "--no-tablespaces",
                "--no-password",
                "--lock-wait-timeout=5000",
            ])
            .arg(format!("--snapshot={snapshot}")),
        &archive,
        &mut error,
        limits,
    )?;
    archive.sync_all()?;
    let manifest = Manifest {
        format: FORMAT,
        catalog,
        server_major,
        source_database: config.get_dbname().unwrap().into(),
        snapshot,
        archive_bytes: archive.metadata()?.len(),
        archive_sha256: sha(&mut archive)?,
        identity,
        structure,
        tables,
    };
    let json = serde_json::to_vec_pretty(&manifest)?;
    if json.len() > MAX_MANIFEST {
        return Err(invalid("Backup manifest exceeds limit"));
    }
    let mut file = create_file(&stage.path().join("manifest.json"))?;
    file.write_all(&json)?;
    file.sync_all()?;
    let seal = Sha256::digest(&json)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let mut seal_file = create_file(&stage.path().join("manifest.sha256"))?;
    writeln!(seal_file, "{seal}")?;
    seal_file.sync_all()?;
    std::fs::remove_file(stage.path().join("password"))?;
    verify(stage.path())?;
    tx.commit()?;
    File::open(stage.path())?.sync_all()?;
    rustix::fs::renameat_with(
        rustix::fs::CWD,
        stage.path(),
        rustix::fs::CWD,
        output,
        rustix::fs::RenameFlags::NOREPLACE,
    )
    .map_err(std::io::Error::from)?;
    let _ = stage.keep();
    File::open(parent)?.sync_all().map_err(|_| {
        invalid(
            "Backup publication durability uncertain; verify the existing output before retrying",
        )
    })?;
    Ok(manifest)
}
pub fn verify(input: &Path) -> Result<Manifest> {
    private_dir(input)?;
    let mut file = private_file(&input.join("manifest.json"))?;
    if file.metadata()?.len() > MAX_MANIFEST as u64 {
        return Err(invalid("Backup manifest exceeds limit"));
    }
    let mut json = vec![];
    file.read_to_end(&mut json)?;
    let mut seal_file = private_file(&input.join("manifest.sha256"))?;
    if seal_file.metadata()?.len() != 65 {
        return Err(invalid("Manifest checksum record has invalid length"));
    }
    let mut seal = String::new();
    seal_file.read_to_string(&mut seal)?;
    let actual = Sha256::digest(&json)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if seal.trim() != actual {
        return Err(invalid("Manifest checksum mismatch"));
    }
    let manifest: Manifest = serde_json::from_slice(&json)?;
    if manifest.format != FORMAT
        || !matches!(manifest.catalog, 7 | 8)
        || !SUPPORTED_MAJORS.contains(&manifest.server_major)
        || manifest.archive_bytes > MAX_BYTES
        || manifest.archive_bytes < 5
        || manifest.tables.len() > 4096
        || manifest.structure.len() > 16384
    {
        return Err(invalid("Unsupported or oversized backup manifest"));
    }
    let mut archive = private_file(&input.join("database.dump"))?;
    let mut magic = [0u8; 5];
    archive.read_exact(&mut magic)?;
    if &magic != b"PGDMP"
        || archive.metadata()?.len() != manifest.archive_bytes
        || sha(&mut archive)? != manifest.archive_sha256
    {
        return Err(invalid(
            "PostgreSQL archive checksum/length/format mismatch",
        ));
    }
    Ok(manifest)
}
pub fn restore(
    config_path: &Path,
    input: &Path,
    pg_restore: &Path,
    limits: Limits,
) -> Result<Manifest> {
    let limits = limits.validate()?;
    let manifest = verify(input)?;
    let uids = manifest
        .identity
        .users
        .iter()
        .map(|u| u.uid)
        .collect::<Vec<_>>();
    let gids = manifest
        .identity
        .groups
        .iter()
        .map(|g| g.0)
        .collect::<Vec<_>>();
    if identity(&uids, &gids)? != manifest.identity {
        return Err(invalid(
            "Backup identity domain/NSS observations differ; remapping is unsupported",
        ));
    }
    let config = config(config_path)?;
    let mut client = connection(&config)?;
    if major(&mut client)? != manifest.server_major {
        return Err(invalid(
            "Snapshot and restore target require the same PostgreSQL major",
        ));
    }
    if !client
        .query_one("SELECT pg_try_advisory_lock($1)", &[&OWNER_LOCK])?
        .get::<_, bool>(0)
    {
        return Err(invalid("Restore target leased by a runtime or restore"));
    }
    if extra_state(&mut client)? {
        return Err(invalid(
            "Restore requires an empty isolated staging database without replication or default privilege metadata",
        ));
    }
    if client.query_one("SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE datname=current_database() AND pid<>pg_backend_pid()) OR EXISTS(SELECT 1 FROM pg_namespace WHERE nspname !~ '^pg_' AND nspname NOT IN ('information_schema','public')) OR EXISTS(SELECT 1 FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public') OR EXISTS(SELECT 1 FROM pg_proc p JOIN pg_namespace n ON n.oid=p.pronamespace WHERE n.nspname='public') OR EXISTS(SELECT 1 FROM pg_type t JOIN pg_namespace n ON n.oid=t.typnamespace WHERE n.nspname='public') OR EXISTS(SELECT 1 FROM pg_extension WHERE extname<>'plpgsql')",&[])?.get::<_,bool>(0) {return Err(invalid("Restore requires an empty isolated staging database; no cleanup/replacement"));}
    let temporary = crate::component_backup::private_stage()
        .prefix("l400-pg-restore-")
        .tempdir()?;
    pgpass(&config, &temporary.path().join("password"))?;
    tool_version(
        pg_restore,
        &config,
        temporary.path(),
        "pg_restore",
        manifest.server_major,
    )?;
    let output = tempfile::tempfile_in(temporary.path())?;
    let mut error = tempfile::tempfile_in(temporary.path())?;
    let mut command = tool(pg_restore, &config, &temporary.path().join("password"));
    command
        .args([
            "--single-transaction",
            "--exit-on-error",
            "--no-owner",
            "--no-acl",
            "--no-tablespaces",
            "--no-password",
        ])
        .arg(format!("--dbname={}", config.get_dbname().unwrap()))
        .stdin(Stdio::from(private_file(&input.join("database.dump"))?));
    run(&mut command, &output, &mut error, limits)?;
    client.batch_execute("REVOKE ALL ON SCHEMA l400_catalog,l400_data FROM PUBLIC; REVOKE ALL ON ALL TABLES IN SCHEMA l400_catalog FROM PUBLIC; REVOKE ALL ON ALL SEQUENCES IN SCHEMA l400_catalog FROM PUBLIC; REVOKE ALL ON ALL FUNCTIONS IN SCHEMA l400_catalog FROM PUBLIC")?;
    let mut tx = client
        .build_transaction()
        .isolation_level(::postgres::IsolationLevel::RepeatableRead)
        .read_only(true)
        .start()?;
    session(&mut tx)?;
    let catalog: i32 = tx
        .query_one(
            "SELECT version FROM l400_catalog.version WHERE singleton",
            &[],
        )?
        .get(0);
    if catalog != manifest.catalog
        || catalog_identity(&mut tx, catalog)? != manifest.identity
        || structure(&mut tx)? != manifest.structure
        || tables(&mut tx, limits.max_bytes)? != manifest.tables
    {
        return Err(invalid(
            "Restored staging database differs from snapshot; keep target isolated and inspect",
        ));
    }
    sequences(&mut tx)?;
    tx.commit()?;
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selective_uid_mapping_preserves_peers_and_secondary_groups() {
        let fixture = || Identity {
            boot: "fixture".into(),
            namespace: "ns".into(),
            uid_map: "u".into(),
            gid_map: "g".into(),
            users: vec![
                User {
                    uid: 1001,
                    name: Some("alice".into()),
                    groups: vec![80, 1001, 8000],
                },
                User {
                    uid: 1002,
                    name: Some("bob".into()),
                    groups: vec![80, 1002],
                },
            ],
            groups: vec![
                (80, Some("l400users".into())),
                (1001, Some("alice".into())),
                (1002, Some("bob".into())),
                (8000, Some("sales".into())),
            ],
        };
        let mut mapped = fixture();
        mapped.rebind_private_pair("ALICE", 1001, 9500).unwrap();
        assert_eq!(mapped.users[0], fixture().users[1]);
        assert_eq!(mapped.users[1].groups, vec![80, 8000, 9500]);
        assert_eq!(mapped.groups[3], (9500, Some("alice".into())));
        assert!(!mapped.matches_for_save(&fixture(), true));
        for (name, id) in [("ALICE", 1002), ("ALICE", 8000), ("BOB", 9500)] {
            assert!(fixture().rebind_private_pair(name, 1001, id).is_err());
        }
        let mut shared = fixture();
        shared.users[1].groups.insert(1, 1001);
        assert!(shared.rebind_private_pair("ALICE", 1001, 9500).is_err());
        let mut unrelated = fixture();
        unrelated.groups[1].1 = Some("unrelated".into());
        assert!(unrelated.rebind_private_pair("ALICE", 1001, 9500).is_err());
    }

    #[test]
    fn client_version_must_match_the_tool_and_server_major() {
        for (version, major, other) in [("18.7", 18, 19), ("19.0", 19, 18)] {
            for tool in ["pg_dump", "pg_restore"] {
                let banner = format!("{tool} (PostgreSQL) {version} (Debian 19.0)\n");
                assert!(matches_tool_version(&banner, tool, major));
                assert!(!matches_tool_version(&banner, tool, other));
                assert!(!matches_tool_version(&banner, "psql", major));
            }
        }
        for version in ["19", "19.", "19beta1", "19.1rc2", "+19.0", "19.0.1"] {
            let banner = format!("pg_dump (PostgreSQL) {version}");
            assert!(!matches_tool_version(&banner, "pg_dump", 19));
        }
    }

    #[test]
    fn external_process_timeout_kills_and_reaps_the_child() {
        let output = tempfile::tempfile().unwrap();
        let mut error = tempfile::tempfile().unwrap();
        let start = Instant::now();
        let mut command = Command::new("/bin/sleep");
        command.arg("10");
        assert!(
            run(
                &mut command,
                &output,
                &mut error,
                Limits {
                    seconds: 1,
                    max_bytes: 1024
                }
            )
            .is_err()
        );
        assert!(start.elapsed() < Duration::from_secs(5));
    }
    #[test]
    fn limits_and_private_inputs_fail_closed() {
        assert!(
            Limits {
                seconds: 0,
                max_bytes: 1
            }
            .validate()
            .is_err()
        );
        assert!(
            Limits {
                seconds: 1,
                max_bytes: MAX_BYTES + 1
            }
            .validate()
            .is_err()
        );
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        std::fs::write(&file, b"private").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(private_file(&file).is_err());
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(private_file(&file).is_ok());
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(private_file(&link).is_err());
        assert!(verify(dir.path()).is_err());
    }
    #[test]
    fn snapshot_identity_records_numeric_accounts_without_remapping() {
        let uid = unsafe { libc::geteuid() };
        let one = identity(&[uid], &[]).unwrap();
        assert_eq!(one, identity(&[uid], &[]).unwrap());
        assert_eq!(one.users[0].uid, uid);
        assert!(!one.boot.is_empty() && !one.namespace.is_empty());
    }
}
