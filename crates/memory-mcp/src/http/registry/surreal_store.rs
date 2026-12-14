//! Durable SurrealDB-backed implementation of every registry owner trait.
//!
//! The control namespace is bound at construction; every read/write
//! resolves against that binding. The store dispatches between the
//! embedded (`Db`) and remote Ws (`Client`) engines by holding each
//! connection behind an enum arm. Every SQL statement that takes
//! user-controlled values uses parameterised queries (`$param`)
//! and bound values.
//!
//! Production code constructs `SurrealRegistryStore::connect(...)` or
//! `SurrealRegistryStore::connect_in_memory(...)`; there is no in-memory
//! or unavailable fallback in the production constructor.

use super::models::*;
use super::storage::{StoreHealth, is_safe_identifier};
use crate::error::MemoryError;
use crate::storage::v4_maintenance::RecoveryAuthorization;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::sync::Arc;
use surrealdb::Surreal;
use surrealdb::engine::local::Db;
use surrealdb::engine::remote::ws::{Ws, Wss};
use surrealdb::opt::auth as surrealdb_auth;

mod handle;
pub use handle::{RegistryDb, SurrealHandle};
mod accounts;
mod api_keys;
mod browser_policy;
mod catalog;
mod identities;
mod maintenance;
mod provisioning;
mod sessions;
mod tenants;
mod usage;

/// Whether a storage message says that a uniqueness constraint was violated.
///
/// SurrealDB spells the same condition two ways: inserting a record that exists
/// says "already exists", while a unique index says "Database index `x` already
/// *contains* …". Both have to be recognized **here**, in one place, because
/// [`map_storage_error`] classifies with this predicate and [`is_conflict_error`]
/// re-detects the result: a message one of them recognizes and the other does not
/// would be classified as a conflict and then treated as something else.
fn is_unique_violation_message(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("already exists")
        || lower.contains("already contains")
        || lower.contains("duplicate")
        || lower.contains("unique")
}

/// Strip an offending value out of a storage error message.
///
/// SurrealDB reports a rejected value in coercion and assertion failures
/// ("found 'xxx'", "Found 42", "but found `x`"). That message becomes a
/// [`MemoryError`], whose `Display` is written to the error log by
/// `control::error::log_internal_error` — and `http::logging` forbids unbounded
/// identifiers there. A rejected display name is user-supplied free text, so it
/// must not survive into the message.
///
/// Two things this deliberately does not depend on, because both vary:
///
/// **Quote pairing.** These messages contain apostrophes of their own
/// ("Couldn't"), so pairing the first two quotes would redact nothing while
/// still leaving the value. The span is taken from the marker instead.
///
/// **How the value is quoted.** A string renders inside quotes
/// (`QuoteStr`), but any other value renders as bare SQL with no quote
/// characters at all, and one engine shape uses backticks. So the span runs
/// from the marker to the next *closing delimiter* — a single quote, a
/// backtick, or whitespace — rather than to the next `'` specifically.
///
/// The surrounding diagnosis — which field, which record, which expectation —
/// is what makes the error useful, and it is bounded.
fn redact_quoted_value(message: &str) -> String {
    const MARKER: &str = "ound ";
    let mut out = String::with_capacity(message.len());
    let mut rest = message;
    while let Some(start) = rest.to_ascii_lowercase().find(MARKER) {
        let (before, after) = rest.split_at(start);
        let value_start = &after[MARKER.len()..];
        // Skip the opening delimiter if the value is quoted, then take
        // everything up to the matching close — or, for a bare value, up to
        // the first space.
        let (lead, body) = match value_start.as_bytes().first() {
            Some(b'\'') | Some(b'`') => value_start.split_at(1),
            _ => ("", value_start),
        };
        let end = body
            .find(|c: char| c == '\'' || c == '`' || c.is_whitespace())
            .unwrap_or(body.len());
        out.push_str(before);
        out.push_str("found ");
        out.push_str(lead);
        out.push_str("<redacted>");
        rest = &body[end..];
    }
    out.push_str(rest);
    out
}

/// Convert a SurrealDB error string into a typed MemoryError.
fn map_storage_error(context: &str, err: impl std::fmt::Display) -> MemoryError {
    let msg = redact_quoted_value(&err.to_string());
    let lower = msg.to_ascii_lowercase();
    if lower.contains("written by surrealdb 3.x") && lower.contains("refused by default") {
        MemoryError::Storage(format!(
            "{context}: stop all writers, make and verify a cold backup, then set SURREAL_EXPERIMENTAL_UPGRADE_FROM_3X=true and retry. This refusal precedes conversion. Back up HTTP control and tenant stores together."
        ))
    } else if is_unique_violation_message(&lower) {
        MemoryError::Conflict(format!("{context}: {msg}"))
    } else if lower.contains("not found") || lower.contains("no record") {
        MemoryError::NotFound(format!("{context}: {msg}"))
    } else {
        MemoryError::Storage(format!("{context}: {msg}"))
    }
}

/// Whether an error [`map_storage_error`] produced came from a uniqueness
/// violation, so a caller that lost the original message can retry or continue.
fn is_conflict_error(error: &MemoryError) -> bool {
    matches!(error, MemoryError::Conflict(message) if is_unique_violation_message(message))
}

/// The first of `sentinels` that a `THROW`-ed statement surfaced in the
/// storage error's text, or `None`.
///
/// A `THROW` inside a guarded transaction reaches the adapter as an opaque
/// storage failure carrying only its own sentinel, so a caller that needs a
/// typed error matches on the token it threw rather than on message prose.
#[cfg(feature = "control-plane")]
fn thrown_token<'a>(error: &MemoryError, sentinels: &[&'a str]) -> Option<&'a str> {
    let MemoryError::Storage(message) = error else {
        return None;
    };
    sentinels
        .iter()
        .copied()
        .find(|token| message.contains(token))
}

/// Engine-level MVCC write conflicts are transient: the datastore
/// explicitly marks the transaction retryable. Hot usage rows see
/// them under concurrent ingest, so quota admission retries them
/// with a short backoff instead of surfacing a 5xx.
fn is_write_conflict(error: &MemoryError) -> bool {
    let message = match error {
        MemoryError::Storage(message) | MemoryError::Conflict(message) => message.as_str(),
        _ => return false,
    };
    let lower = message.to_ascii_lowercase();
    lower.contains("write conflict") || lower.contains("retry the transaction")
}

#[cfg(feature = "control-plane")]
fn classify_deletion_error(error: MemoryError) -> MemoryError {
    match error {
        MemoryError::Storage(message) => {
            let lower = message.to_ascii_lowercase();
            if lower.contains("deletion challenge")
                || lower.contains("account is not active")
                || lower.contains("tombstone")
            {
                MemoryError::Conflict(message)
            } else {
                MemoryError::Storage(message)
            }
        }
        other => other,
    }
}

/// Durable control-namespace registry store.
pub struct SurrealRegistryStore {
    db: RegistryDb,
    namespace: String,
    database: String,
    /// SQL fault seam (plan §5). Production never arms it, so it is inert
    /// for every real deployment; tests arm a needle to fail a named
    /// local-admin statement and prove the adapter rolls back cleanly.
    /// Only the `control-plane` local-admin statements consult it, so it
    /// is compiled with them.
    #[cfg(feature = "control-plane")]
    sql_faults: crate::platform::fault_injection::SqlFaultHook,
}

fn datetime_value(value: &Value) -> Option<DateTime<Utc>> {
    let raw = value
        .as_str()
        .or_else(|| value.get("Datetime").and_then(Value::as_str))
        .or_else(|| value.get("datetime").and_then(Value::as_str))?;
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|parsed| parsed.with_timezone(&Utc))
}

fn required_datetime(row: &Value, field: &str) -> Result<DateTime<Utc>, MemoryError> {
    datetime_value(row.get(field).unwrap_or(&Value::Null))
        .ok_or_else(|| MemoryError::Storage(format!("registry row has invalid {field}")))
}

fn record_id_value(value: &Value) -> Option<String> {
    fn key_without_table(value: &str) -> String {
        // Surreal's textual record id looks like
        // `<table>:<key>`. The `<key>` may be a UUID, a number, or
        // a backtick-quoted string for arbitrary identifiers; strip
        // both the table prefix and any surrounding backticks so
        // downstream `type::record($table, $id)` calls receive a
        // bare key. The textual id is sufficient for the InMemory
        // bootstrap path; the Surreal side uses the same key.
        let stripped = value
            .rsplit_once(':')
            .map_or_else(|| value.to_owned(), |(_, key)| key.to_owned());
        stripped
            .strip_circumfix('`', '`')
            .map(str::to_owned)
            .unwrap_or(stripped)
    }
    match value {
        Value::String(value) => Some(key_without_table(value)),
        Value::Object(object) => object
            .get("key")
            .or_else(|| object.get("id"))
            .and_then(|value| value.as_str())
            .map(key_without_table)
            .or_else(|| object.get("RecordId").and_then(record_id_value)),
        _ => None,
    }
}

fn row_id(row: &Value, fallback: &str) -> String {
    row.get("id")
        .and_then(record_id_value)
        .unwrap_or_else(|| fallback.to_owned())
}

fn bytes_value(value: &Value) -> Option<[u8; 32]> {
    if let Some(hex_value) = value.as_str() {
        let bytes = hex::decode(hex_value).ok()?;
        return bytes.try_into().ok();
    }
    let array = value.get("0").or(Some(value)).and_then(Value::as_array)?;
    let bytes = array
        .iter()
        .map(|item| item.as_u64().and_then(|value| u8::try_from(value).ok()))
        .collect::<Option<Vec<_>>>()?;
    bytes.try_into().ok()
}

fn status_from_row<T: serde::de::DeserializeOwned>(
    row: &Value,
    field: &str,
) -> Result<T, MemoryError> {
    let value = row
        .get(field)
        .cloned()
        .ok_or_else(|| MemoryError::Storage(format!("registry row has no {field}")))?;
    serde_json::from_value(value)
        .map_err(|error| MemoryError::Storage(format!("decode registry {field}: {error}")))
}

fn required_u64(row: &Value, field: &str) -> Result<u64, MemoryError> {
    row.get(field)
        .and_then(Value::as_u64)
        .ok_or_else(|| MemoryError::Storage(format!("registry row has invalid {field}")))
}

fn required_u32(row: &Value, field: &str) -> Result<u32, MemoryError> {
    let value = required_u64(row, field)?;
    u32::try_from(value)
        .map_err(|_| MemoryError::Storage(format!("registry row has out-of-range {field}")))
}

fn encoded_status<T: serde::Serialize>(status: T, field: &str) -> Result<String, MemoryError> {
    let value = serde_json::to_value(status)
        .map_err(|error| MemoryError::Storage(format!("encode {field}: {error}")))?;
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| MemoryError::Storage(format!("encode {field} did not produce a string")))
}

fn returned_version(rows: &[Value], operation: &str) -> Result<u64, MemoryError> {
    rows.first()
        .and_then(|row| row.get("version"))
        .and_then(Value::as_u64)
        .ok_or_else(|| MemoryError::Storage(format!("{operation} returned an invalid version")))
}

fn decode_account(row: &Value) -> Result<Account, MemoryError> {
    Ok(Account {
        id: row_id(row, ""),
        status: status_from_row(row, "status")?,
        tenant_id: row
            .get("tenant_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        created_at: required_datetime(row, "created_at")?,
        // Absent on rows written before migration 052, which is the same shape
        // as "this account has no display name".
        display_name: row
            .get("display_name")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

fn decode_tenant(row: &Value) -> Result<Tenant, MemoryError> {
    let binding = row
        .get("namespace_binding")
        .and_then(Value::as_object)
        .ok_or_else(|| MemoryError::Storage("tenant row has no namespace_binding".into()))?;
    let lease = row.get("provisioning_lease").and_then(|value| {
        let object = value.as_object()?;
        Some(ProvisioningLeaseState {
            owner_id: object.get("owner_id")?.as_str()?.to_owned(),
            lease_id: object.get("lease_id")?.as_str()?.to_owned(),
            expires_at: datetime_value(object.get("expires_at")?)?,
            fencing_generation: object.get("fencing_generation")?.as_u64()?,
            heartbeat_at: datetime_value(object.get("heartbeat_at")?)?,
        })
    });
    Ok(Tenant {
        id: row_id(row, ""),
        status: status_from_row(row, "status")?,
        namespace_binding: NamespaceBinding {
            namespace: binding
                .get("namespace")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            database: binding
                .get("database")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        },
        plan_version: row.get("plan_version").and_then(Value::as_u64).unwrap_or(0) as u32,
        schema_version: row
            .get("schema_version")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32,
        retry_stage: row
            .get("retry_stage")
            .and_then(Value::as_str)
            .map(|value| serde_json::from_value(Value::String(value.to_owned())))
            .transpose()
            .map_err(|error| MemoryError::Storage(format!("decode retry_stage: {error}")))?,
        provisioning_lease: lease,
        created_at: required_datetime(row, "created_at")?,
        version: row.get("version").and_then(Value::as_u64).unwrap_or(0),
    })
}

fn decode_api_key(row: &Value) -> Result<ApiKey, MemoryError> {
    let verifier = bytes_value(row.get("verifier").unwrap_or(&Value::Null))
        .ok_or_else(|| MemoryError::Storage("api key verifier is invalid".into()))?;
    Ok(ApiKey {
        id: row_id(row, ""),
        account_id: row
            .get("account_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        name: row
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        verifier: KeyedVerifier(verifier),
        status: status_from_row(row, "status")?,
        created_at: required_datetime(row, "created_at")?,
        expires_at: row.get("expires_at").and_then(datetime_value),
        last_used_at: row.get("last_used_at").and_then(datetime_value),
        version: row.get("version").and_then(Value::as_u64).unwrap_or(0),
        grants: match row.get("grants") {
            None | Some(Value::Null) => Vec::new(),
            Some(value) => serde_json::from_value(value.clone())
                .map_err(|error| MemoryError::Storage(format!("decode api key grants: {error}")))?,
        },
    })
}

impl SurrealRegistryStore {
    /// Build against an already-constructed engine. The caller
    /// is responsible for `use_ns`/`use_db` if needed; the store
    /// rebinds on every call so concurrent use is safe.
    pub async fn connect(target: &crate::config::SurrealTargetConfig) -> Result<Self, MemoryError> {
        Self::connect_with_v4_maintenance(target, false, RecoveryAuthorization::None).await
    }

    pub(crate) async fn connect_with_v4_maintenance(
        target: &crate::config::SurrealTargetConfig,
        allow_remote_v4_index_rebuild: bool,
        recovery: RecoveryAuthorization,
    ) -> Result<Self, MemoryError> {
        let store = Self::connect_unmigrated(target).await?;
        store
            .apply_migrations_with_v4_maintenance(allow_remote_v4_index_rebuild, recovery)
            .await?;
        Ok(store)
    }

    /// Connect a privileged engine for tenant namespace creation and binding.
    /// This deliberately does not apply control-plane migrations: the caller
    /// uses it for the tenant target, which may point at a different database.
    pub async fn connect_engine(
        target: &crate::config::SurrealTargetConfig,
    ) -> Result<crate::http::registry::PrivilegedEngine, MemoryError> {
        let store = Self::connect_unmigrated(target).await?;
        Ok(store.privileged_engine())
    }

    pub(crate) async fn connect_unmigrated(
        target: &crate::config::SurrealTargetConfig,
    ) -> Result<Self, MemoryError> {
        let store = Self::open_unbound(target).await?;
        store
            .handle()
            .use_ns_db(store.namespace(), store.database())
            .await?;
        Ok(store)
    }

    pub(crate) async fn inspect_engine(
        target: &crate::config::SurrealTargetConfig,
    ) -> Result<crate::http::registry::PrivilegedEngine, MemoryError> {
        Ok(Self::open_unbound(target).await?.privileged_engine())
    }

    pub(crate) async fn connect_existing_registry(
        target: &crate::config::SurrealTargetConfig,
    ) -> Result<Self, MemoryError> {
        let store = Self::open_unbound(target).await?;
        let engine = store.privileged_engine();
        if !engine.list_namespaces().await?.contains(&store.namespace) {
            return Err(MemoryError::Unavailable(
                "missing registry namespace".into(),
            ));
        }
        engine
            .require_database(store.namespace(), store.database())
            .await?;
        store
            .handle()
            .use_ns_db(store.namespace(), store.database())
            .await?;
        Ok(store)
    }

    async fn open_unbound(
        target: &crate::config::SurrealTargetConfig,
    ) -> Result<Self, MemoryError> {
        let url = target.url.trim();
        let db = if url == "mem://" || url == "mem" {
            let db = Surreal::new::<surrealdb::engine::local::Mem>(())
                .await
                .map_err(|err| map_storage_error("mem engine init", err))?;
            RegistryDb::Local(Arc::new(db))
        } else if let Some(rest) = url
            .strip_prefix("surrealkv://")
            .or_else(|| url.strip_prefix("rocksdb://"))
        {
            use surrealdb::opt::Config as SurrealOptConfig;
            use surrealdb::opt::auth::Root;
            use surrealdb::opt::capabilities::Capabilities;
            if rest.trim().is_empty() {
                return Err(MemoryError::Validation(
                    "SurrealKV registry path is empty".into(),
                ));
            }
            let root = Root {
                username: target.username.clone(),
                password: target.password.clone(),
            };
            let cfg = SurrealOptConfig::default()
                .user(root.clone())
                .capabilities(Capabilities::default());
            let cfg = if crate::config::experimental_upgrade_from_3x() {
                cfg.datastore_option("experimental_upgrade_from_3x", true)
            } else {
                cfg
            };
            let db = Surreal::new::<surrealdb::engine::local::SurrealKv>((rest, cfg))
                .await
                .map_err(|err| map_storage_error("SurrealKV init", err))?;
            db.signin(root)
                .await
                .map_err(|err| map_storage_error("SurrealKV auth", err))?;
            RegistryDb::Local(Arc::new(db))
        } else if let Some(rest) = url.strip_prefix("ws://") {
            let db = Surreal::new::<Ws>(rest)
                .await
                .map_err(|err| map_storage_error("remote init", err))?;
            Self::signin_remote(&db, target).await?;
            RegistryDb::Remote(Arc::new(db))
        } else if let Some(rest) = url.strip_prefix("wss://") {
            let db = Surreal::new::<Wss>(rest)
                .await
                .map_err(|err| map_storage_error("remote init", err))?;
            Self::signin_remote(&db, target).await?;
            RegistryDb::Remote(Arc::new(db))
        } else {
            return Err(MemoryError::Validation(format!(
                "unsupported registry url scheme: {url}"
            )));
        };
        let namespace = target.namespace.trim().to_owned();
        let database = target.database.trim().to_owned();
        if !is_safe_identifier(&namespace) {
            return Err(MemoryError::Validation(format!(
                "registry namespace '{namespace}' is not a safe identifier"
            )));
        }
        if !is_safe_identifier(&database) {
            return Err(MemoryError::Validation(format!(
                "registry database '{database}' is not a safe identifier"
            )));
        }
        Ok(Self {
            db,
            namespace,
            database,
            #[cfg(feature = "control-plane")]
            sql_faults: crate::platform::fault_injection::SqlFaultHook::new(),
        })
    }

    async fn signin_remote<C: surrealdb::Connection>(
        db: &Surreal<C>,
        target: &crate::config::SurrealTargetConfig,
    ) -> Result<(), MemoryError> {
        if target.username.is_empty() || target.password.is_empty() {
            return Err(MemoryError::ConfigInvalid(
                "remote SurrealDB registry credentials are required".into(),
            ));
        }
        db.signin(surrealdb_auth::Root {
            username: target.username.clone(),
            password: target.password.clone(),
        })
        .await
        .map_err(|err| map_storage_error("remote auth", err))?;
        Ok(())
    }

    /// Build against an in-memory engine for tests and apply the same durable
    /// registry migrations as production.
    pub async fn connect_in_memory(namespace: &str, database: &str) -> Result<Self, MemoryError> {
        let db = Surreal::new::<surrealdb::engine::local::Mem>(())
            .await
            .map_err(|err| map_storage_error("mem engine init", err))?;
        let store = Self::from_local_db(Arc::new(db), namespace, database).await?;
        store.apply_migrations().await?;
        Ok(store)
    }

    /// Bind a caller-owned local engine. Tests use this to create two store
    /// instances over one shared Mem engine and prove persistence across handles.
    pub async fn from_local_db(
        db: Arc<Surreal<Db>>,
        namespace: &str,
        database: &str,
    ) -> Result<Self, MemoryError> {
        if !is_safe_identifier(namespace) || !is_safe_identifier(database) {
            return Err(MemoryError::Validation(
                "registry namespace/database must be safe identifiers".into(),
            ));
        }
        let store = Self {
            db: RegistryDb::Local(db),
            namespace: namespace.to_owned(),
            database: database.to_owned(),
            #[cfg(feature = "control-plane")]
            sql_faults: crate::platform::fault_injection::SqlFaultHook::new(),
        };
        store.handle().use_ns_db(namespace, database).await?;
        Ok(store)
    }

    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    pub fn database(&self) -> &str {
        &self.database
    }

    fn handle(&self) -> &dyn SurrealHandle {
        self.db.as_dyn()
    }

    /// Convert the connected registry handle into the privileged engine seam.
    pub fn privileged_engine(&self) -> crate::http::registry::PrivilegedEngine {
        match &self.db {
            RegistryDb::Remote(db) => crate::http::registry::PrivilegedEngine::Remote(db.clone()),
            RegistryDb::Local(db) => crate::http::registry::PrivilegedEngine::Local(db.clone()),
        }
    }
}

#[async_trait::async_trait]
impl StoreHealth for SurrealRegistryStore {
    async fn ping(&self) -> bool {
        self.handle().ping().await
    }
}

#[cfg(feature = "control-plane")]
mod local_admin;
#[cfg(feature = "control-plane")]
pub mod local_admin_rate;
#[cfg(feature = "control-plane")]
pub use local_admin_rate::rate_bucket_cleanup_scheduler_job;
#[cfg(all(test, feature = "control-plane"))]
mod local_admin_remote;

#[cfg(test)]
mod tests;
