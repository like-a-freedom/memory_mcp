//! Durable request identity within one already-bound namespace.
//!
//! This is an internal reservation only. It does not authorize an operation,
//! commit items, charge quota, or make a request safe to expose over MCP.

use std::sync::Arc;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::error::MemoryError;
use crate::storage::{BoundDbClient, DbClient};

pub(crate) const RETRY_CONFLICT: &str = "retry key already used for a different request";

#[derive(Clone)]
pub struct RequestStoreClient {
    db: BoundDbClient,
}

impl RequestStoreClient {
    pub fn new(db: Arc<dyn DbClient>, namespace: impl Into<String>) -> Self {
        Self {
            db: BoundDbClient::new(db, namespace),
        }
    }

    /// Reserve a retry identity for a parsed request, or return the existing one.
    /// The caller must supply the authenticated stable owner and authorize replay.
    pub async fn reserve_remember(
        &self,
        owner: &str,
        key: &str,
        payload: &Value,
    ) -> Result<String, MemoryError> {
        if key.trim().is_empty() {
            return Err(MemoryError::Validation(
                "request owner and retry key must not be blank".into(),
            ));
        }
        self.reserve(owner, &format!("keyed:{key}"), payload).await
    }

    /// Allocate an independent operation identity when no retry key is supplied.
    pub async fn reserve_fresh_remember(
        &self,
        owner: &str,
        payload: &Value,
    ) -> Result<String, MemoryError> {
        let key = format!("fresh:{}", uuid::Uuid::new_v4().simple());
        self.reserve(owner, &key, payload).await
    }

    pub(super) async fn reserve_task(
        &self,
        owner: &str,
        task: &str,
        payload: &Value,
    ) -> Result<String, MemoryError> {
        self.reserve(owner, &format!("task:{task}"), payload).await
    }

    async fn reserve(
        &self,
        owner: &str,
        key: &str,
        payload: &Value,
    ) -> Result<String, MemoryError> {
        if owner.trim().is_empty() || key.trim().is_empty() {
            return Err(MemoryError::Validation(
                "request owner and retry key must not be blank".into(),
            ));
        }
        let mut canonical = payload.clone();
        canonical.sort_all_objects();
        let bytes = serde_json::to_vec(&json!({"wire_version": 1, "payload": canonical})).map_err(
            |error| MemoryError::Validation(format!("invalid request payload: {error}")),
        )?;
        let digest = hex::encode(Sha256::digest(bytes));
        if let Some(id) = self.existing_request(owner, key, &digest).await? {
            return Ok(id);
        }
        let request_id = format!("req_{}", uuid::Uuid::new_v4().simple());
        let vars = json!({"owner": owner, "key": key, "digest": digest, "request_id": request_id});
        let write = self.db.transaction_query(
            "CREATE agent_request SET request_id = $request_id, owner_id = $owner, operation = 'remember', retry_key = $key, payload_digest = $digest",
            Some(vars.clone()),
        ).await;
        match self.existing_request(owner, key, &digest).await? {
            Some(id) => Ok(id),
            None => match write {
                Err(error) => Err(error),
                Ok(()) => Err(MemoryError::Storage("reserved request is missing".into())),
            },
        }
    }

    async fn existing_request(
        &self,
        owner: &str,
        key: &str,
        digest: &str,
    ) -> Result<Option<String>, MemoryError> {
        let rows = self.db.query(
            "SELECT request_id, payload_digest FROM agent_request WHERE owner_id = $owner AND operation = 'remember' AND retry_key = $key LIMIT 1",
            Some(json!({"owner": owner, "key": key})),
        ).await?;
        let rows = rows
            .as_array()
            .ok_or_else(|| MemoryError::Storage("request lookup returned invalid rows".into()))?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        let stored_digest = row
            .get("payload_digest")
            .and_then(Value::as_str)
            .ok_or_else(|| MemoryError::Storage("request digest is invalid".into()))?;
        if stored_digest != digest {
            return Err(MemoryError::Conflict(RETRY_CONFLICT.into()));
        }
        let id = row
            .get("request_id")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| MemoryError::Storage("request identity is invalid".into()))?;
        Ok(Some(id))
    }
}
