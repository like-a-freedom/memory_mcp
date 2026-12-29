//! Durable app session store.
//!
//! The store wraps a `BoundDbClient` bound to a specific
//! tenant namespace. Every call carries the tenant
//! binding in the WHERE clause; a handle that resolves
//! to a row in another tenant's namespace is a not-found
//! from this client's perspective and never reveals
//! cross-tenant ownership.
//!
//! Concurrency model: optimistic versioning. `open`
//! inserts a row at version=1 with a fresh opaque
//! handle. `command` runs `UPDATE WHERE version = $expected
//! RETURN version`; on success the new version is
//! `expected+1` and `idle_expiry` is bumped to
//! `min(now + 30m, absolute_expiry)`. A failed CAS
//! returns `MemoryError::Conflict` and never mutates
//! payload or expiry.

use std::sync::Arc;

use serde_json::Value;

use crate::error::MemoryError;
use crate::storage::client::BoundDbClient;

/// Idle window. The cleanup pass physically
/// deletes rows whose `idle_expiry` is in the past.
pub const IDLE_EXPIRY_SECS: i64 = 30 * 60;
/// Hard ceiling on session lifetime. A session whose
/// `absolute_expiry` is in the past is deleted by the
/// cleanup pass; `command` caps `idle_expiry` at
/// `absolute_expiry`.
pub const ABSOLUTE_EXPIRY_SECS: i64 = 24 * 60 * 60;
/// Maximum open app sessions per tenant. Enforced in
/// `open` before insert; matches
/// `Plan::max_open_app_sessions`.
pub const MAX_OPEN_PER_TENANT: i64 = crate::models::registry::DEFAULT_MAX_OPEN_APP_SESSIONS as i64;

/// Durable app-session projection returned to the MCP adapter.
#[derive(Debug, Clone)]
pub struct AppSessionRecord {
    pub handle: String,
    pub tenant_id: String,
    pub app: String,
    pub version: u64,
    pub payload: Value,
    pub idle_expiry: chrono::DateTime<chrono::Utc>,
    pub absolute_expiry: chrono::DateTime<chrono::Utc>,
}

pub struct AppSessionStore {
    db: Arc<BoundDbClient>,
    outbox_enabled: bool,
    owner: Option<String>,
}

impl AppSessionStore {
    pub fn new(db: Arc<BoundDbClient>) -> Self {
        Self {
            db,
            outbox_enabled: false,
            owner: None,
        }
    }

    /// One request-local binding. Control sessions have no operator owner.
    #[cfg(feature = "mcp-apps")]
    pub(crate) fn for_operator(&self, actor: &str) -> Self {
        Self {
            db: self.db.clone(),
            outbox_enabled: self.outbox_enabled,
            owner: Some(actor.to_owned()),
        }
    }

    fn stored_payload(&self, payload: Value) -> Value {
        match &self.owner {
            Some(actor) => serde_json::json!({"operator_owner":actor,"state":payload}),
            None => payload,
        }
    }

    /// Enable atomic tenant-change events for the HTTP runtime. Stdio/test
    /// stores leave this disabled because they do not provision the outbox.
    pub fn with_outbox(mut self) -> Self {
        self.outbox_enabled = true;
        self
    }

    /// Open a new app session. The returned handle is an
    /// opaque 32-byte URL-safe string; the version starts
    /// at 1. `open` is the gate that enforces the
    /// per-tenant cap; a tenant at the cap returns
    /// `MemoryError::Conflict("app_session_cap_reached")`.
    pub async fn open(
        &self,
        tenant_id: &str,
        app: &str,
        payload: Value,
    ) -> Result<(String, u64), MemoryError> {
        self.open_with_limit(tenant_id, app, payload, MAX_OPEN_PER_TENANT as u32)
            .await
    }

    /// Open a session with the durable plan's cap. The shared admission row
    /// makes concurrent writers conflict even when creating distinct handles
    /// without an outbox. It is separate from the event sequence.
    pub async fn open_with_limit(
        &self,
        tenant_id: &str,
        app: &str,
        payload: Value,
        max_open_per_tenant: u32,
    ) -> Result<(String, u64), MemoryError> {
        let now = chrono::Utc::now();
        let idle_expiry = now + chrono::Duration::seconds(IDLE_EXPIRY_SECS);
        let absolute_expiry = now + chrono::Duration::seconds(ABSOLUTE_EXPIRY_SECS);
        let handle = generate_handle();
        let event_sql = if self.outbox_enabled {
            " LET $event_seq = (UPDATE tenant_change_sequence:default SET value = value + 1 RETURN AFTER)[0].value; CREATE tenant_change_event SET event_seq = $event_seq, resource_id = $event_resource, rev = 1, change_kind = 'app_session_opened', created_at = time::now();"
        } else {
            ""
        };
        let result = self
            .db
            .query(
                &format!(
                    "BEGIN TRANSACTION; \
                     UPSERT tenant_change_sequence:session_admission SET value = (value ?? 0) + 1; \
                     LET $active = (SELECT VALUE count() FROM app_session \
                        WHERE tenant_id = $tenant_id AND absolute_expiry > type::datetime($now) AND idle_expiry > type::datetime($now) GROUP ALL)[0] ?? 0; \
                     IF $active >= $max_open {{ THROW 'app_session_cap_reached'; }}; \
                     CREATE app_session SET \
                        handle = $handle, tenant_id = $tenant_id, app = $app, version = 1, \
                        payload = $payload, idle_expiry = type::datetime($idle_expiry), \
                        absolute_expiry = type::datetime($absolute_expiry);{event_sql} \
                     COMMIT TRANSACTION;"
                ),
                Some(serde_json::json!({
                    "handle": handle,
                    "tenant_id": tenant_id,
                    "app": app,
                    "payload": self.stored_payload(payload),
                    "max_open": i64::from(max_open_per_tenant),
                    "now": Self::to_surreal_datetime(now),
                    "idle_expiry": Self::to_surreal_datetime(idle_expiry),
                    "absolute_expiry": Self::to_surreal_datetime(absolute_expiry),
                    "event_resource": format!("ui://memory/app/{app}/{handle}"),
                })),
            )
            .await;
        match result {
            Ok(_) => Ok((handle, 1)),
            Err(MemoryError::Storage(message)) if message.contains("app_session_cap_reached") => {
                Err(MemoryError::Conflict("app_session_cap_reached".into()))
            }
            Err(error) => Err(error),
        }
    }

    /// Convert a `chrono::DateTime<Utc>` into the
    /// ISO-8601 string Surreal's `type::datetime()`
    /// cast accepts. The string is passed as a query
    /// parameter; the SQL `type::datetime($arg)` does
    /// the wire conversion.
    fn to_surreal_datetime(t: chrono::DateTime<chrono::Utc>) -> String {
        t.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
    }

    /// Optimistic-versioning mutation. Returns the new
    /// version on success or `MemoryError::Conflict` on a
    /// stale CAS, missing handle, expired session, or
    /// cross-tenant handle.
    pub async fn load(
        &self,
        tenant_id: &str,
        handle: &str,
    ) -> Result<Option<AppSessionRecord>, MemoryError> {
        let result = self
            .db
            .query(
                "SELECT * FROM app_session WHERE tenant_id = $tenant_id AND handle = $handle AND (payload.operator_owner ?? NULL) = $owner AND absolute_expiry > time::now() AND idle_expiry > time::now() LIMIT 1;",
                Some(serde_json::json!({"tenant_id": tenant_id, "handle": handle,"owner":self.owner})),
            )
            .await?;
        let rows: Vec<Value> = serde_json::from_value(result)
            .map_err(|error| MemoryError::Storage(format!("app_session load: {error}")))?;
        let Some(row) = rows.into_iter().next() else {
            return Ok(None);
        };
        let parse_datetime = |name: &str| {
            row.get(name)
                .and_then(Value::as_str)
                .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
                .map(|value| value.with_timezone(&chrono::Utc))
                .ok_or_else(|| MemoryError::Storage(format!("app_session load: invalid {name}")))
        };
        Ok(Some(AppSessionRecord {
            handle: row
                .get("handle")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            tenant_id: row
                .get("tenant_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            app: row
                .get("app")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            version: row.get("version").and_then(Value::as_u64).unwrap_or(0),
            payload: if self.owner.is_some() {
                row["payload"]
                    .get("state")
                    .cloned()
                    .ok_or_else(|| MemoryError::Storage("invalid operator session".into()))?
            } else {
                row.get("payload").cloned().unwrap_or(Value::Null)
            },
            idle_expiry: parse_datetime("idle_expiry")?,
            absolute_expiry: parse_datetime("absolute_expiry")?,
        }))
    }

    /// Claim this exact snapshot before writing any approved facts.
    #[cfg(feature = "mcp-apps")]
    pub(crate) async fn begin_review_commit(
        &self,
        tenant_id: &str,
        handle: &str,
        version: u64,
    ) -> Result<u64, MemoryError> {
        let rows = self.db.query_rows(
            "UPDATE app_session SET version += 1, payload.review_commit_pending = true \
             WHERE tenant_id = $tenant_id AND handle = $handle AND app = 'ingestion_review' \
             AND (payload.operator_owner ?? NULL) = $owner AND version = $version \
             AND absolute_expiry > time::now() AND idle_expiry > time::now() RETURN version",
            Some(serde_json::json!({"tenant_id":tenant_id,"handle":handle,"owner":self.owner,"version":version})),
        ).await?;
        if rows.is_empty() {
            return Err(MemoryError::Conflict(
                "app session changed or expired".into(),
            ));
        }
        Ok(version + 1)
    }

    pub async fn command(
        &self,
        tenant_id: &str,
        handle: &str,
        expected_version: u64,
        mutation: Value,
    ) -> Result<u64, MemoryError> {
        if self.outbox_enabled {
            return self
                .command_with_event(tenant_id, handle, expected_version, mutation)
                .await;
        }
        let now = chrono::Utc::now();
        let new_idle = now + chrono::Duration::seconds(IDLE_EXPIRY_SECS);
        // The CAS predicate is `version = $expected AND
        // handle = $handle AND both expiry deadlines are in the future`.
        // The CappedIdleExpiry rule is enforced in the
        // RETURN projection: idle_expiry becomes
        // `min($new_idle, absolute_expiry)` so a session
        // near its absolute ceiling does not get its
        // idle window extended past the ceiling.
        let result = self
            .db
            .query(
                "UPDATE app_session SET version = $expected + 1, payload = $mutation, idle_expiry = IF absolute_expiry < type::datetime($new_idle) THEN absolute_expiry ELSE type::datetime($new_idle) END WHERE tenant_id = $tenant_id AND handle = $handle AND (payload.operator_owner ?? NULL) = $owner AND version = $expected AND (payload.review_commit_pending ?? false) = false AND absolute_expiry > time::now() AND idle_expiry > time::now() RETURN version;",
                Some(serde_json::json!({
                    "tenant_id": tenant_id,
                    "handle": handle,
                    "expected": expected_version,
                    "mutation": self.stored_payload(mutation),
                    "owner": self.owner,
                    "new_idle": Self::to_surreal_datetime(new_idle),
                })),
            )
            .await?;
        let rows: Vec<serde_json::Value> = serde_json::from_value(result)
            .map_err(|e| MemoryError::Storage(format!("app_session command: {e}")))?;
        let Some(row) = rows.first() else {
            return Err(MemoryError::Conflict(format!(
                "app_session command: stale version {expected_version} for handle {handle}"
            )));
        };
        let new_version = row
            .get("version")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| MemoryError::Storage("app_session command: no version".into()))?;
        if new_version != expected_version + 1 {
            return Err(MemoryError::Conflict(format!(
                "app_session command: version drift expected {} got {new_version}",
                expected_version + 1
            )));
        }
        Ok(new_version)
    }

    async fn command_with_event(
        &self,
        tenant_id: &str,
        handle: &str,
        expected_version: u64,
        mutation: Value,
    ) -> Result<u64, MemoryError> {
        let current = self
            .load(tenant_id, handle)
            .await?
            .ok_or_else(|| MemoryError::Conflict("app session is unknown or expired".into()))?;
        let now = chrono::Utc::now();
        let new_idle = now + chrono::Duration::seconds(IDLE_EXPIRY_SECS);
        let resource_id = format!("ui://memory/app/{}/{handle}", current.app);
        let mutation = crate::platform::persistence::outbox::TenantMutation::new(
            "LET $updated = UPDATE app_session SET version = $expected + 1, payload = $mutation, idle_expiry = IF absolute_expiry < type::datetime($new_idle) THEN absolute_expiry ELSE type::datetime($new_idle) END WHERE tenant_id = $tenant_id AND handle = $handle AND (payload.operator_owner ?? NULL) = $owner AND version = $expected AND (payload.review_commit_pending ?? false) = false AND absolute_expiry > time::now() AND idle_expiry > time::now() RETURN AFTER; IF array::len($updated) = 0 { THROW 'app_session version conflict'; }",
            serde_json::json!({
                "tenant_id": tenant_id,
                "handle": handle,
                "expected": expected_version,
                "mutation": self.stored_payload(mutation),
                "owner": self.owner,
                "new_idle": Self::to_surreal_datetime(new_idle),
            }),
        )?;
        crate::platform::persistence::outbox::commit_tenant_mutation_with_event(
            &self.db,
            mutation,
            crate::platform::persistence::outbox::TenantChangeEvent {
                sequence: 0,
                resource_id,
                revision: expected_version.saturating_add(1),
                change_kind: "app_session_updated".into(),
                created_at: now,
            },
            &self.db.fault_injector,
        )
        .await
        .map(|()| expected_version.saturating_add(1))
        .map_err(|error| match error {
            MemoryError::Storage(message) if message.contains("app_session version conflict") => {
                MemoryError::Conflict("app session has changed or expired".into())
            }
            other => other,
        })
    }

    /// Close a session. The DELETE is parameterized on
    /// `handle`; an unknown handle is a no-op. HTTP runtimes also emit the
    /// invalidation atomically with the delete.
    pub async fn close(&self, tenant_id: &str, handle: &str) -> Result<(), MemoryError> {
        let Some(current) = self.load(tenant_id, handle).await? else {
            return Ok(());
        };
        self.close_version(tenant_id, handle, &current.app, current.version, false)
            .await
    }

    /// The closing event and the conditional delete must describe the same
    /// version. Cancellation cannot consume a snapshot reserved for commit.
    pub(crate) async fn close_version(
        &self,
        tenant_id: &str,
        handle: &str,
        app: &str,
        version: u64,
        committing: bool,
    ) -> Result<(), MemoryError> {
        let sql = "DELETE FROM app_session WHERE tenant_id = $tenant_id AND handle = $handle \
                   AND (payload.operator_owner ?? NULL) = $owner AND version = $version \
                   AND (payload.review_commit_pending ?? false) = $committing \
                   AND absolute_expiry > time::now() AND idle_expiry > time::now() RETURN BEFORE";
        let vars = serde_json::json!({"tenant_id":tenant_id,"handle":handle,"owner":self.owner,
            "version":version,"committing":committing});
        let conflict =
            || MemoryError::Conflict("app session changed, committing or expired".into());
        if !self.outbox_enabled {
            if self.db.query_rows(sql, Some(vars)).await?.is_empty() {
                return Err(conflict());
            }
            return Ok(());
        }
        let mutation = crate::platform::persistence::outbox::TenantMutation::new(
            format!(
                "LET $closed = {sql}; IF array::len($closed) = 0 {{ THROW 'app_session version conflict'; }}"
            ),
            vars,
        )?;
        crate::platform::persistence::outbox::commit_tenant_mutation_with_event(
            &self.db,
            mutation,
            crate::platform::persistence::outbox::TenantChangeEvent {
                sequence: 0,
                resource_id: format!("ui://memory/app/{app}/{handle}"),
                revision: version,
                change_kind: "app_session_closed".into(),
                created_at: chrono::Utc::now(),
            },
            &self.db.fault_injector,
        )
        .await
        .map_err(|error| match error {
            MemoryError::Storage(message) if message.contains("app_session version conflict") => {
                conflict()
            }
            other => other,
        })
    }

    /// Physically delete every row whose idle or absolute deadline has passed.
    ///
    /// The owner of the `app_session` table holds this, because it is the only
    /// place that needs to know the expiry columns. It replaces two
    /// hand-written copies of the same DELETE — one in the app-session cleanup
    /// scheduler, one in the account-deletion recovery path — which had drifted
    /// apart: the scheduler matched "does not exist" on the message text and
    /// swallowed it, while recovery matched a narrower set of phrasings
    /// entirely. Both now get the same behaviour, and the missing-table case is
    /// handled by the store-wide `BoundDbClient::query_rows` recipe instead of
    /// by string matching, so a new SurrealDB phrasing cannot silently turn
    /// into a failed deletion pass.
    ///
    /// Returns the number of rows deleted. A tenant that never opened an app
    /// session may have no `app_session` table at all; that degrades to zero
    /// rather than failing the caller, which is what lets the deletion-recovery
    /// path run this unconditionally.
    pub async fn delete_expired(&self) -> Result<u64, MemoryError> {
        let rows = self
            .db
            .query_rows(
                "DELETE FROM app_session \
                 WHERE idle_expiry <= time::now() OR absolute_expiry <= time::now() \
                 RETURN id;",
                None,
            )
            .await?;
        Ok(rows.len() as u64)
    }
}

/// Generate an opaque 32-byte URL-safe handle. The
/// randomness is sufficient for the lifetime of a single
/// session; a collision under a 32-byte random namespace
/// is a non-event for any realistic concurrency.
fn generate_handle() -> String {
    let mut bytes = [0u8; 32];
    for slot in bytes.iter_mut() {
        *slot = rand::random::<u8>();
    }
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

use base64::Engine;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::client::{BoundDbClient, DbClient, SurrealDbClient};
    use surrealdb::Surreal;
    use surrealdb::engine::local::Mem;

    use crate::http::test_db::{QueryHook, with_hook};

    enum Expiry {
        Idle,
        Absolute,
    }

    struct ExpireBeforeCommand {
        handle: String,
        deadline: Expiry,
    }

    #[async_trait::async_trait]
    impl QueryHook for ExpireBeforeCommand {
        async fn before(&self, db: &dyn DbClient, sql: &str, ns: &str) -> Result<(), MemoryError> {
            if sql.contains("UPDATE app_session SET version") {
                let expire = match self.deadline {
                    Expiry::Absolute => {
                        "UPDATE app_session SET absolute_expiry = time::now() WHERE handle = $handle"
                    }
                    Expiry::Idle => {
                        "UPDATE app_session SET idle_expiry = time::now() WHERE handle = $handle"
                    }
                };
                db.query(expire, Some(serde_json::json!({"handle": self.handle})), ns)
                    .await?;
            }
            Ok(())
        }
    }

    async fn fresh_store() -> AppSessionStore {
        let db = Surreal::new::<Mem>(()).await.unwrap();
        db.use_ns("app_session_tests")
            .use_db("memory")
            .await
            .unwrap();
        // `from_prebound` (Local engine) wires the engine
        // for real; `from_prebound_mem` discards the
        // connection and only exists for tests that never
        // issue a successful query. We need successful
        // queries, so use the Local variant with a Mem
        // engine.
        let client = Arc::new(SurrealDbClient::from_prebound(
            db,
            "app_session_tests",
            "error",
        ));
        // The migration runner applies 040_app_sessions.surql
        // for production tenants; the test path runs the
        // migration inline so the table exists before the
        // first `open`. The inline definition drops
        // SCHEMAFULL on payload so test fixtures can store
        // arbitrary nested fields; the production schema
        // file is the source of truth for the wire shape.
        client
            .query(
                "DEFINE TABLE app_session SCHEMAFULL; \
                 DEFINE FIELD handle ON app_session TYPE string; \
                 DEFINE FIELD tenant_id ON app_session TYPE string; \
                 DEFINE FIELD app ON app_session TYPE string; \
                 DEFINE FIELD version ON app_session TYPE int; \
                 DEFINE FIELD payload ON app_session TYPE object FLEXIBLE; \
                 DEFINE FIELD idle_expiry ON app_session TYPE datetime; \
                 DEFINE FIELD absolute_expiry ON app_session TYPE datetime; \
                 DEFINE TABLE tenant_change_sequence SCHEMAFULL; \
                 DEFINE FIELD value ON tenant_change_sequence TYPE int; \
                 UPSERT tenant_change_sequence:default SET value = 0; \
                 DEFINE TABLE tenant_change_event SCHEMAFULL; \
                 DEFINE FIELD event_seq ON tenant_change_event TYPE int; \
                 DEFINE FIELD resource_id ON tenant_change_event TYPE string; \
                 DEFINE FIELD rev ON tenant_change_event TYPE int; \
                 DEFINE FIELD change_kind ON tenant_change_event TYPE string; \
                 DEFINE FIELD created_at ON tenant_change_event TYPE datetime;",
                None,
                "app_session_tests",
            )
            .await
            .expect("define app_session table");
        let bound = Arc::new(BoundDbClient::new(client, "app_session_tests"));
        AppSessionStore::new(bound)
    }

    fn sample_payload() -> Value {
        serde_json::json!({"items": [], "selection": {}})
    }

    #[tokio::test]
    async fn open_app_returns_handle_and_initial_version() {
        let store = fresh_store().await;
        let (handle, version) = store
            .open("ten_a", "review", sample_payload())
            .await
            .expect("open succeeds");
        assert!(
            !handle.is_empty(),
            "handle must be a non-empty opaque string"
        );
        assert_eq!(version, 1, "fresh open must return version=1");
    }

    #[cfg(feature = "streamable-http")]
    #[tokio::test]
    async fn outbox_enabled_open_emits_one_atomic_change_event() {
        let mut store = fresh_store().await;
        store.outbox_enabled = true;
        let (handle, version) = store
            .open_with_limit("ten_event", "graph", sample_payload(), 1)
            .await
            .expect("open with outbox");
        assert_eq!(version, 1);
        let second_open = store
            .open_with_limit("ten_event", "graph", sample_payload(), 1)
            .await;
        std::assert_matches!(
            second_open, Err(MemoryError::Conflict(message)) if message == "app_session_cap_reached"
        );
        let events = store
            .db
            .query(
                "SELECT * FROM tenant_change_event WHERE resource_id = $resource",
                Some(serde_json::json!({
                    "resource": format!("ui://memory/app/graph/{handle}"),
                })),
            )
            .await
            .expect("read event");
        let events: Vec<Value> = serde_json::from_value(events).expect("parse events");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["event_seq"], 1);
        assert_eq!(events[0]["change_kind"], "app_session_opened");
        let next_version = store
            .command("ten_event", &handle, version, sample_payload())
            .await
            .expect("command with outbox");
        assert_eq!(next_version, 2);
        store
            .close("ten_event", &handle)
            .await
            .expect("close with outbox");
        let all_events = store
            .db
            .query("SELECT * FROM tenant_change_event ORDER BY event_seq", None)
            .await
            .expect("read all events");
        let all_events: Vec<Value> = serde_json::from_value(all_events).expect("parse all events");
        assert_eq!(all_events.len(), 3);
        assert_eq!(all_events[1]["change_kind"], "app_session_updated");
        assert_eq!(all_events[2]["change_kind"], "app_session_closed");
    }

    #[tokio::test]
    async fn app_command_with_stale_version_returns_conflict() {
        let store = fresh_store().await;
        let (handle, _v) = store
            .open("ten_a", "review", sample_payload())
            .await
            .expect("open");
        // First command at version=1 advances to 2.
        let next = store
            .command("ten_a", &handle, 1, sample_payload())
            .await
            .expect("first command advances");
        assert_eq!(next, 2);
        // Replaying at the stale version=1 must conflict.
        let result = store.command("ten_a", &handle, 1, sample_payload()).await;
        std::assert_matches!(
            result,
            Err(MemoryError::Conflict(_)),
            "stale CAS must return Conflict, got: {result:?}"
        );
    }

    #[tokio::test]
    async fn outbox_command_with_stale_version_returns_conflict_without_event() {
        let mut store = fresh_store().await;
        store.outbox_enabled = true;
        let (handle, version) = store
            .open("ten_a", "review", sample_payload())
            .await
            .unwrap();
        store
            .command("ten_a", &handle, version, sample_payload())
            .await
            .unwrap();

        let result = store
            .command("ten_a", &handle, version, sample_payload())
            .await;

        std::assert_matches!(result, Err(MemoryError::Conflict(_)), "got: {result:?}");
        let events: Vec<Value> = serde_json::from_value(
            store
                .db
                .query("SELECT * FROM tenant_change_event", None)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(events.len(), 2);
    }

    #[tokio::test]
    async fn session_lookup_and_close_are_tenant_bound() {
        let store = fresh_store().await;
        let (handle, version) = store
            .open("ten_a", "review", sample_payload())
            .await
            .expect("open");
        assert!(store.load("ten_b", &handle).await.unwrap().is_none());
        let loaded = store
            .load("ten_a", &handle)
            .await
            .expect("load")
            .expect("session");
        assert_eq!(loaded.version, version);
        store
            .close("ten_b", &handle)
            .await
            .expect("foreign close is a no-op");
        assert!(store.load("ten_a", &handle).await.unwrap().is_some());
        store.close("ten_a", &handle).await.expect("close");
        assert!(store.load("ten_a", &handle).await.unwrap().is_none());
    }

    async fn assert_expired_at_update(mut store: AppSessionStore, deadline: Expiry) {
        let (handle, version) = store
            .open("tenant", "review", sample_payload())
            .await
            .unwrap();
        store.db = with_hook(
            &store.db,
            Arc::new(ExpireBeforeCommand {
                handle: handle.clone(),
                deadline,
            }),
        );
        let result = store
            .command("tenant", &handle, version, sample_payload())
            .await;
        assert!(
            matches!(result, Err(MemoryError::Conflict(_))),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn outbox_command_rejects_absolute_expiry_after_initial_load() {
        assert_expired_at_update(fresh_store().await.with_outbox(), Expiry::Absolute).await;
    }

    #[tokio::test]
    async fn command_rejects_absolute_expiry_after_request_time_is_captured() {
        assert_expired_at_update(fresh_store().await, Expiry::Absolute).await;
    }

    #[tokio::test]
    async fn command_rejects_expiry_after_request_time_is_captured() {
        assert_expired_at_update(fresh_store().await, Expiry::Idle).await;
    }

    #[tokio::test]
    async fn outbox_command_rejects_expiry_after_initial_load() {
        assert_expired_at_update(fresh_store().await.with_outbox(), Expiry::Idle).await;
    }

    #[tokio::test]
    async fn idle_expired_session_cannot_be_extended_by_command() {
        let store = fresh_store().await;
        let (handle, version) = store
            .open("tenant", "review", sample_payload())
            .await
            .unwrap();
        store
            .db
            .query(
                "UPDATE app_session SET idle_expiry = time::now() - 1s WHERE handle = $handle",
                Some(serde_json::json!({"handle":handle})),
            )
            .await
            .unwrap();
        let result = store
            .command("tenant", &handle, version, sample_payload())
            .await;
        assert!(
            matches!(result, Err(MemoryError::Conflict(_))),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn idle_expired_session_is_not_loadable() {
        let store = fresh_store().await;
        let (handle, _) = store
            .open("tenant", "review", sample_payload())
            .await
            .unwrap();
        store
            .db
            .query(
                "UPDATE app_session SET idle_expiry = time::now() - 1s WHERE handle = $handle",
                Some(serde_json::json!({"handle":handle})),
            )
            .await
            .unwrap();
        assert!(store.load("tenant", &handle).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn closing_a_session_frees_its_capacity() {
        let store = fresh_store().await;
        let (handle, _) = store
            .open_with_limit("tenant", "review", sample_payload(), 1)
            .await
            .unwrap();
        store.close("tenant", &handle).await.unwrap();
        assert!(
            store
                .open_with_limit("tenant", "review", sample_payload(), 1)
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn idle_expired_session_does_not_consume_capacity() {
        let store = fresh_store().await;
        let (handle, _) = store
            .open_with_limit("tenant", "review", sample_payload(), 1)
            .await
            .unwrap();
        store
            .db
            .query(
                "UPDATE app_session SET idle_expiry = time::now() - 1s WHERE handle = $handle",
                Some(serde_json::json!({"handle":handle})),
            )
            .await
            .unwrap();
        let result = store
            .open_with_limit("tenant", "review", sample_payload(), 1)
            .await;
        assert!(result.is_ok(), "{result:?}");
    }

    #[tokio::test]
    async fn concurrent_session_opens_share_the_final_slot() {
        let store = fresh_store().await;
        store
            .open_with_limit("tenant", "review", sample_payload(), 2)
            .await
            .unwrap();
        let attempt = || store.open_with_limit("tenant", "review", sample_payload(), 2);
        let (first, second) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::join!(attempt(), attempt())
        })
        .await
        .expect("opens complete");
        assert!(
            matches!(
                (&first, &second),
                (Ok(_), Err(MemoryError::Conflict(_))) | (Err(MemoryError::Conflict(_)), Ok(_))
            ),
            "{first:?} {second:?}"
        );
    }

    #[tokio::test]
    async fn opening_beyond_two_active_sessions_is_rejected() {
        let store = fresh_store().await;
        store
            .open_with_limit("tenant", "review", sample_payload(), 2)
            .await
            .unwrap();
        store
            .open_with_limit("tenant", "review", sample_payload(), 2)
            .await
            .unwrap();
        let result = store
            .open_with_limit("tenant", "review", sample_payload(), 2)
            .await;
        assert!(
            matches!(result, Err(MemoryError::Conflict(_))),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn app_session_count_per_tenant_is_capped_at_32() {
        let store = fresh_store().await;
        for _ in 0..32 {
            store
                .open("ten_c", "review", sample_payload())
                .await
                .expect("within cap");
        }
        let result = store.open("ten_c", "review", sample_payload()).await;
        assert!(
            matches!(result, Err(MemoryError::Conflict(_))),
            "{result:?}"
        );
    }
}
