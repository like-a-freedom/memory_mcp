//! App-session state store.
//!
//! Owns session identity, expiry, and payload persistence. Returns
//! [`MemoryError`]s; the MCP layer maps them to protocol errors.

#![cfg_attr(not(feature = "mcp-apps"), allow(dead_code))]

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::{DateTime, Utc};
use serde_json::Value;
use tokio::sync::RwLock;

use crate::error::MemoryError;

#[derive(Debug, Clone)]
pub(crate) struct AppSessionState {
    pub(crate) app: String,
    pub(crate) expires_at: Option<DateTime<Utc>>,
    pub(crate) payload: Value,
}

struct SessionEntry {
    state: AppSessionState,
    command: Arc<tokio::sync::Mutex<()>>,
}

#[derive(Clone)]
pub(crate) struct SessionManager {
    sessions: Arc<RwLock<std::collections::HashMap<String, SessionEntry>>>,
    counter: Arc<AtomicU64>,
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(RwLock::new(std::collections::HashMap::new())),
            counter: Arc::new(AtomicU64::new(1)),
        }
    }

    pub fn next_session_id(&self) -> String {
        let id = self.counter.fetch_add(1, Ordering::Relaxed);
        format!("ses:{id:04}")
    }

    pub async fn insert(&self, session_id: String, session: AppSessionState) {
        self.sessions.write().await.insert(
            session_id,
            SessionEntry {
                state: session,
                command: Arc::default(),
            },
        );
    }

    /// Keep a local command exclusive until its effects and session changes
    /// are complete, without holding the map lock across awaits.
    pub async fn command_guard(
        &self,
        session_id: &str,
    ) -> Result<tokio::sync::OwnedMutexGuard<()>, MemoryError> {
        let lock = self
            .sessions
            .read()
            .await
            .get(session_id)
            .ok_or_else(|| unknown_session(session_id))?
            .command
            .clone();
        Ok(lock.lock_owned().await)
    }

    pub async fn get(&self, session_id: &str) -> Result<AppSessionState, MemoryError> {
        self.sessions
            .read()
            .await
            .get(session_id)
            .map(|entry| entry.state.clone())
            .ok_or_else(|| unknown_session(session_id))
    }

    pub async fn get_valid(&self, session_id: &str) -> Result<AppSessionState, MemoryError> {
        let session = self.get(session_id).await?;
        if session
            .expires_at
            .is_some_and(|expires_at| expires_at <= Utc::now())
        {
            self.sessions.write().await.remove(session_id);
            return Err(MemoryError::Validation(format!(
                "App session expired: {session_id}"
            )));
        }

        Ok(session)
    }

    pub async fn replace_payload(
        &self,
        session_id: &str,
        payload: Value,
    ) -> Result<AppSessionState, MemoryError> {
        let mut sessions = self.sessions.write().await;
        let session = sessions
            .get_mut(session_id)
            .ok_or_else(|| unknown_session(session_id))?;
        session.state.payload = payload;
        Ok(session.state.clone())
    }

    pub async fn remove(&self, session_id: &str) -> Result<AppSessionState, MemoryError> {
        self.sessions
            .write()
            .await
            .remove(session_id)
            .map(|entry| entry.state)
            .ok_or_else(|| unknown_session(session_id))
    }

    pub async fn purge_expired(&self) -> usize {
        let now = Utc::now();
        let mut sessions = self.sessions.write().await;
        let before = sessions.len();
        sessions.retain(|_, session| {
            session
                .state
                .expires_at
                .is_none_or(|expires_at| expires_at > now)
        });
        before.saturating_sub(sessions.len())
    }

    /// Creates a session with an enriched payload (meta block with TTL).
    ///
    /// Payload enrichment is protocol-neutral; the MCP layer shapes the
    /// [`crate::mcp::response::OpenAppResult`] envelope on top.
    pub async fn create(
        &self,
        app: &str,
        lifetime: SessionLifetime,
        payload: Value,
    ) -> (String, Value) {
        let SessionLifetime {
            created_at,
            expires_at,
        } = lifetime;
        let ttl_seconds = expires_at.map(|expiry| (expiry - created_at).num_seconds());
        let session_id = self.next_session_id();
        let mut payload = payload;
        if !payload.is_object() {
            payload = serde_json::json!({});
        }
        payload["app"] = Value::from(app);
        payload["session_id"] = Value::from(session_id.as_str());
        payload["meta"] = serde_json::json!({
            "created_at": created_at.to_rfc3339(),
            "ttl_seconds": ttl_seconds,
            "expires_at": expires_at.map(|value| value.to_rfc3339()),
        });
        self.insert(
            session_id.clone(),
            AppSessionState {
                app: app.to_string(),
                expires_at,
                payload: payload.clone(),
            },
        )
        .await;

        (session_id, payload)
    }
}

pub(crate) fn unknown_session(session_id: &str) -> MemoryError {
    MemoryError::NotFound(format!("Unknown or closed app session: {session_id}"))
}

/// Freeze both instants before an inline review can persist its source.
/// Creating the session later cannot turn a valid lifetime into a refusal.
pub(crate) struct SessionLifetime {
    created_at: DateTime<Utc>,
    expires_at: Option<DateTime<Utc>>,
}

impl SessionLifetime {
    pub(crate) fn new(
        created_at: DateTime<Utc>,
        ttl_seconds: Option<i64>,
    ) -> Result<Self, MemoryError> {
        use chrono::Datelike;
        let expires_at = ttl_seconds
            .map(|seconds| {
                chrono::Duration::try_seconds(seconds)
                    .filter(|_| seconds > 0)
                    .and_then(|duration| created_at.checked_add_signed(duration))
                    .filter(|expires| expires.year() <= 9999)
                    .ok_or_else(|| {
                        MemoryError::Validation(
                            "ttl_seconds must be positive and produce an RFC 3339 expiration date."
                                .into(),
                        )
                    })
            })
            .transpose()?;
        Ok(Self {
            created_at,
            expires_at,
        })
    }
}

pub(crate) fn with_session_metadata(mut view: Value, state: &Value) -> Value {
    for key in ["app", "session_id", "meta"] {
        if let Some(value) = state.get(key) {
            view[key] = value.clone();
        }
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use serde_json::json;

    #[tokio::test]
    async fn session_expiry_matches_the_returned_lifetime() {
        let sessions = SessionManager::new();
        let opened = crate::shared::temporal::parse_iso("9999-12-31T22:59:59Z").expect("boundary");
        let lifetime = SessionLifetime::new(opened, Some(3600)).expect("last representable hour");
        let (id, payload) = sessions
            .create("inspector", lifetime, json!({"data":"value"}))
            .await;
        let saved = sessions.get_valid(&id).await.expect("read");
        let created = crate::shared::temporal::parse_iso(
            payload["meta"]["created_at"].as_str().expect("created"),
        )
        .expect("instant");
        assert_eq!(created, opened);
        assert_eq!(saved.expires_at, Some(created + Duration::hours(1)));
        assert_eq!(
            payload["meta"]["expires_at"],
            saved.expires_at.expect("expiry").to_rfc3339()
        );
        assert_eq!(payload["meta"]["ttl_seconds"], 3600);
        assert_eq!(payload["data"], "value");
        assert_eq!(payload["session_id"], id);
        assert_eq!(payload["app"], "inspector");
    }

    #[tokio::test]
    async fn omitted_lifetime_keeps_the_local_session_open() {
        let sessions = SessionManager::new();
        let lifetime = SessionLifetime::new(Utc::now(), None).expect("no expiry");
        let (id, payload) = sessions.create("diff", lifetime, json!({})).await;
        assert!(
            sessions
                .get_valid(&id)
                .await
                .expect("read")
                .expires_at
                .is_none()
        );
        assert!(payload["meta"]["expires_at"].is_null());
        assert!(payload["meta"]["ttl_seconds"].is_null());
    }

    #[tokio::test]
    async fn get_valid_rejects_expired_session() {
        let manager = SessionManager::new();
        manager
            .insert(
                "ses:9999".to_string(),
                AppSessionState {
                    app: "diff".to_string(),
                    expires_at: Some(Utc::now() - Duration::seconds(1)),
                    payload: json!({"app": "diff"}),
                },
            )
            .await;

        let err = manager
            .get_valid("ses:9999")
            .await
            .expect_err("expired session should be rejected");
        assert!(err.to_string().contains("expired"));
        assert!(
            manager.get("ses:9999").await.is_err(),
            "expired session should be purged"
        );
    }

    #[tokio::test]
    async fn purge_expired_removes_only_expired_sessions() {
        let manager = SessionManager::new();
        manager
            .insert(
                "ses:expired".to_string(),
                AppSessionState {
                    app: "diff".to_string(),
                    expires_at: Some(Utc::now() - Duration::seconds(1)),
                    payload: json!({}),
                },
            )
            .await;
        manager
            .insert(
                "ses:live".to_string(),
                AppSessionState {
                    app: "diff".to_string(),
                    expires_at: Some(Utc::now() + Duration::seconds(30)),
                    payload: json!({}),
                },
            )
            .await;

        assert_eq!(manager.purge_expired().await, 1);
        assert!(manager.get("ses:expired").await.is_err());
        assert!(manager.get("ses:live").await.is_ok());
    }
}
