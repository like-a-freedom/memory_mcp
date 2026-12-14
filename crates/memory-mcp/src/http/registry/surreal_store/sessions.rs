use super::{SurrealRegistryStore, map_storage_error, required_datetime, row_id};
use crate::error::MemoryError;
use crate::http::registry::models::{BrowserPolicyFence, DeletionChallengeRecord};
use crate::http::registry::storage::SessionStore;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};

/// OIDC policy guard fragment shared by every OIDC-only session and
/// flow operation.
///
/// It is a constant 4-statement fragment, so within any guarded
/// transaction it occupies result indices 1..=4 (index 0 is the opening
/// `BEGIN TRANSACTION`) and the method-specific statement is index 5.
/// A `THROW` aborts the transaction and is surfaced by `query_json_at`
/// before any result is decoded. The caller binds `$expected_epoch` to
/// the fence joined at startup; a missing or ambiguous singleton, a
/// deployment that does not enable `oidc`, or a stale epoch all fail the
/// transaction.
///
/// The row is read with `LIMIT 2` so "exactly one row" is a checked
/// precondition rather than an assumption about which row the engine
/// returns: a second row now fails loudly instead of being silently
/// ignored. `methods` is authoritative and `mode` only supplies the value
/// for a row created before migration 048.
#[cfg(feature = "control-plane")]
const OIDC_POLICY_GUARD: &str = r#"
LET $policy = (SELECT mode, epoch, methods FROM browser_auth_policy LIMIT 2);
IF array::len($policy) != 1 { THROW 'no_policy'; };
IF NOT ('oidc' IN $policy[0].methods ?? [$policy[0].mode]) { THROW 'mode_mismatch'; };
IF $policy[0].epoch != $expected_epoch { THROW 'epoch_mismatch'; };
"#;

#[async_trait::async_trait]
impl SessionStore for SurrealRegistryStore {
    #[cfg(feature = "control-plane")]
    async fn store_session(
        &self,
        policy: &BrowserPolicyFence,
        session: &crate::control::session::ControlPlaneSession,
    ) -> Result<(), MemoryError> {
        if session.browser_policy_epoch != Some(policy.epoch) {
            return Err(MemoryError::Conflict(
                "session epoch does not match the durable policy".into(),
            ));
        }
        // Statement order: `BEGIN`(0) guard(1..=4) `CREATE`(5) `COMMIT`(6).
        let sql = format!(
            "BEGIN TRANSACTION;{OIDC_POLICY_GUARD}
            CREATE type::record($table, $id) SET id = $id, cookie_hash = $cookie_hash, account_id = $account_id, browser_policy_epoch = $expected_epoch, auth_time = type::datetime($auth_time), idle_expiry = type::datetime($idle_expiry), absolute_expiry = type::datetime($absolute_expiry);
            COMMIT TRANSACTION;",
        );
        self.handle()
            .query_json_at(
                &sql,
                Some(json!({
                    "expected_epoch": policy.epoch,
                    "table": "control_plane_session",
                    "id": session.id,
                    "cookie_hash": session.cookie_hash,
                    "account_id": session.account_id,
                    "auth_time": session.auth_time.to_rfc3339(),
                    "idle_expiry": session.idle_expiry.to_rfc3339(),
                    "absolute_expiry": session.absolute_expiry.to_rfc3339(),
                })),
                5,
            )
            .await
            .map_err(|err| map_storage_error("store_session", err))?;
        Ok(())
    }

    #[cfg(feature = "control-plane")]
    async fn find_session(
        &self,
        policy: &BrowserPolicyFence,
        cookie_hash: &str,
    ) -> Result<Option<crate::control::session::ControlPlaneSession>, MemoryError> {
        // Statement order: `BEGIN`(0) guard(1..=4) `SELECT`(5) `COMMIT`(6).
        // The `browser_policy_epoch` predicate excludes sessions created
        // before the epoch column existed (decode as `NONE`), so an
        // upgraded deployment requires a fresh login.
        let sql = format!(
            "BEGIN TRANSACTION;{OIDC_POLICY_GUARD}
            SELECT * FROM type::table($table) WHERE cookie_hash = $cookie AND browser_policy_epoch = $expected_epoch AND idle_expiry > time::now() AND absolute_expiry > time::now() LIMIT 1;
            COMMIT TRANSACTION;",
        );
        let rows = self
            .handle()
            .query_json_at(
                &sql,
                Some(json!({
                    "expected_epoch": policy.epoch,
                    "table": "control_plane_session",
                    "cookie": cookie_hash,
                })),
                5,
            )
            .await
            .map_err(|err| map_storage_error("find_session", err))?;
        let Some(row) = rows.into_iter().next() else {
            return Ok(None);
        };
        let cookie_hash = row
            .get("cookie_hash")
            .and_then(Value::as_str)
            .ok_or_else(|| MemoryError::Storage("session cookie hash missing".into()))?;
        let session = crate::control::session::ControlPlaneSession {
            id: row_id(&row, ""),
            cookie_hash: cookie_hash.to_owned(),
            account_id: row
                .get("account_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            browser_policy_epoch: row.get("browser_policy_epoch").and_then(Value::as_u64),
            auth_time: required_datetime(&row, "auth_time")?,
            idle_expiry: required_datetime(&row, "idle_expiry")?,
            absolute_expiry: required_datetime(&row, "absolute_expiry")?,
        };
        if session.idle_expiry <= Utc::now()
            || session.absolute_expiry <= Utc::now()
            || session.browser_policy_epoch != Some(policy.epoch)
        {
            return Ok(None);
        }
        Ok(Some(session))
    }

    #[cfg(feature = "control-plane")]
    async fn touch_session(
        &self,
        policy: &BrowserPolicyFence,
        session_id: &str,
        cookie_hash: &str,
    ) -> Result<(), MemoryError> {
        // Statement order: `BEGIN`(0) guard(1..=4) `UPDATE`(5) `COMMIT`(6).
        // The idle deadline is computed from database time; the `WHERE`
        // clause refuses to extend a missing, expired or epoch-stale row,
        // and `UPDATE` never recreates a row.
        let sql = format!(
            "BEGIN TRANSACTION;{OIDC_POLICY_GUARD}
            UPDATE type::record($table, $id) SET idle_expiry = IF time::now() + 1800s < absolute_expiry THEN time::now() + 1800s ELSE absolute_expiry END WHERE cookie_hash = $cookie AND browser_policy_epoch = $expected_epoch AND idle_expiry > time::now() AND absolute_expiry > time::now() RETURN AFTER;
            COMMIT TRANSACTION;",
        );
        let rows = self
            .handle()
            .query_json_at(
                &sql,
                Some(json!({
                    "expected_epoch": policy.epoch,
                    "table": "control_plane_session",
                    "id": session_id,
                    "cookie": cookie_hash,
                })),
                5,
            )
            .await
            .map_err(|error| map_storage_error("touch session", error))?;
        if rows.is_empty() {
            return Err(MemoryError::NotFound("session not found".into()));
        }
        Ok(())
    }

    #[cfg(feature = "control-plane")]
    async fn delete_session(
        &self,
        policy: &BrowserPolicyFence,
        cookie_hash: &str,
    ) -> Result<(), MemoryError> {
        // Statement order: `BEGIN`(0) guard(1..=4) `DELETE`(5) `COMMIT`(6).
        let sql = format!(
            "BEGIN TRANSACTION;{OIDC_POLICY_GUARD}
            DELETE FROM control_plane_session WHERE cookie_hash = $cookie_hash AND browser_policy_epoch = $expected_epoch RETURN BEFORE;
            COMMIT TRANSACTION;",
        );
        let rows = self
            .handle()
            .query_json_at(
                &sql,
                Some(json!({
                    "expected_epoch": policy.epoch,
                    "cookie_hash": cookie_hash,
                })),
                5,
            )
            .await
            .map_err(|error| map_storage_error("delete session", error))?;
        if rows.is_empty() {
            return Err(MemoryError::NotFound("session not found".into()));
        }
        Ok(())
    }

    #[cfg(feature = "control-plane")]
    async fn store_oidc_request(
        &self,
        policy: &BrowserPolicyFence,
        state_hash: &str,
        sealed_payload: &[u8],
        aead_nonce: &[u8; 12],
    ) -> Result<(), MemoryError> {
        let payload_b64 = base64_encode(sealed_payload);
        let nonce_arr: Vec<u8> = aead_nonce.to_vec();
        // Statement order: `BEGIN`(0) guard(1..=4) `CREATE`(5) `COMMIT`(6).
        let sql = format!(
            "BEGIN TRANSACTION;{OIDC_POLICY_GUARD}
            CREATE type::record($table, $id) SET state_hash = $state, sealed_payload = $payload, aead_nonce = $nonce, expires_at = type::datetime($expires_at), created_at = time::now();
            COMMIT TRANSACTION;",
        );
        self.handle()
            .query_json_at(
                &sql,
                Some(json!({
                    "expected_epoch": policy.epoch,
                    "table": "oidc_request",
                    "id": state_hash,
                    "state": state_hash,
                    "payload": payload_b64,
                    "nonce": nonce_arr,
                    "expires_at": (Utc::now() + chrono::Duration::minutes(10)).to_rfc3339(),
                })),
                5,
            )
            .await
            .map_err(|err| map_storage_error("store_oidc_request", err))?;
        Ok(())
    }

    #[cfg(feature = "control-plane")]
    async fn take_oidc_request(
        &self,
        policy: &BrowserPolicyFence,
        state_hash: &str,
    ) -> Result<Option<(Vec<u8>, [u8; 12])>, MemoryError> {
        // Statement order: `BEGIN`(0) guard(1..=4) `DELETE`(5) `COMMIT`(6).
        let sql = format!(
            "BEGIN TRANSACTION;{OIDC_POLICY_GUARD}
            DELETE type::record($table, $id) WHERE state_hash = $state AND expires_at > time::now() RETURN BEFORE;
            COMMIT TRANSACTION;",
        );
        let rows = self
            .handle()
            .query_json_at(
                &sql,
                Some(json!({
                    "expected_epoch": policy.epoch,
                    "table": "oidc_request",
                    "id": state_hash,
                    "state": state_hash,
                })),
                5,
            )
            .await
            .map_err(|err| map_storage_error("take_oidc_request", err))?;
        let Some(row) = rows.into_iter().next() else {
            return Ok(None);
        };
        let payload_b64 = row
            .get("sealed_payload")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let nonce_arr = row.get("aead_nonce").and_then(|v| v.as_array()).cloned();
        let payload = payload_b64
            .ok_or_else(|| MemoryError::Storage("oidc_request payload missing".into()))?;
        let nonce =
            nonce_arr.ok_or_else(|| MemoryError::Storage("oidc_request nonce missing".into()))?;
        let nonce_bytes = nonce
            .iter()
            .map(|value| value.as_u64().and_then(|number| u8::try_from(number).ok()))
            .collect::<Option<Vec<_>>>()
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or_else(|| MemoryError::Storage("oidc_request nonce is invalid".into()))?;
        let payload = base64_decode(&payload).map_err(|error| {
            MemoryError::Storage(format!("oidc_request payload is invalid: {error}"))
        })?;
        Ok(Some((payload, nonce_bytes)))
    }

    #[cfg(feature = "control-plane")]
    async fn create_deletion_challenge(
        &self,
        challenge: &DeletionChallengeRecord,
    ) -> Result<(), MemoryError> {
        let consumed_assignment = if challenge.consumed_at.is_some() {
            "consumed_at = type::datetime($consumed_at)"
        } else {
            "consumed_at = NONE"
        };
        let sql = format!(
            "CREATE type::record($table, $id) SET id = $id, verifier = $verifier, account_id = $account_id, session_id = $session_id, expires_at = type::datetime($expires_at), {consumed_assignment}, created_at = time::now()"
        );
        self.handle()
            .query_json(
                &sql,
                Some(json!({
                    "table": "deletion_challenge",
                    "id": challenge.id,
                    "verifier": challenge.verifier,
                    "account_id": challenge.account_id,
                    "session_id": challenge.session_id,
                    "expires_at": challenge.expires_at.to_rfc3339(),
                    "consumed_at": challenge.consumed_at.map(|value| value.to_rfc3339()),
                })),
            )
            .await
            .map_err(|error| map_storage_error("create deletion challenge", error))?;
        Ok(())
    }

    #[cfg(feature = "control-plane")]
    async fn consume_deletion_challenge(
        &self,
        verifier: &str,
        account_id: &str,
        session_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "UPDATE type::table($table) SET consumed_at = type::datetime($now) WHERE verifier = $verifier AND account_id = $account_id AND session_id = $session_id AND consumed_at IS NONE AND expires_at > type::datetime($now) RETURN AFTER",
                Some(json!({"table": "deletion_challenge", "verifier": verifier, "account_id": account_id, "session_id": session_id, "now": now.to_rfc3339()})),
            )
            .await
            .map_err(|error| map_storage_error("consume deletion challenge", error))?;
        if rows.is_empty() {
            return Err(MemoryError::Conflict(
                "deletion challenge is invalid or expired".into(),
            ));
        }
        Ok(())
    }
}

#[allow(dead_code)]
fn base64_encode(bytes: &[u8]) -> String {
    let mut buf = Vec::with_capacity(bytes.len().div_ceil(3) * 4);
    // Minimal RFC 4648 base64 encoder.
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        buf.push(ALPHABET[(b0 >> 2) as usize]);
        buf.push(ALPHABET[(((b0 & 0b11) << 4) | (b1 >> 4)) as usize]);
        if chunk.len() > 1 {
            buf.push(ALPHABET[(((b1 & 0b1111) << 2) | (b2 >> 6)) as usize]);
        } else {
            buf.push(b'=');
        }
        if chunk.len() > 2 {
            buf.push(ALPHABET[(b2 & 0b111111) as usize]);
        } else {
            buf.push(b'=');
        }
    }
    String::from_utf8_lossy_owned(buf)
}

#[allow(dead_code, clippy::all)]
fn base64_decode(input: &str) -> Result<Vec<u8>, &'static str> {
    fn val(c: u8) -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }

    let bytes = input.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err("length is not a multiple of four");
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for (chunk_index, chunk) in bytes.chunks_exact(4).enumerate() {
        let a = val(chunk[0]).ok_or("invalid character")?;
        let b = val(chunk[1]).ok_or("invalid character")?;
        let padding_at_two = chunk[2] == b'=';
        let padding_at_three = chunk[3] == b'=';
        if padding_at_two && !padding_at_three {
            return Err("invalid padding");
        }
        if (padding_at_two || padding_at_three) && chunk_index + 1 != bytes.len() / 4 {
            return Err("padding must be at the end");
        }
        let c = if padding_at_two {
            0
        } else {
            val(chunk[2]).ok_or("invalid character")?
        };
        let d = if padding_at_three {
            0
        } else {
            val(chunk[3]).ok_or("invalid character")?
        };
        out.push((a << 2) | (b >> 4));
        if !padding_at_two {
            out.push((b << 4) | (c >> 2));
        }
        if !padding_at_three {
            out.push((c << 6) | d);
        }
    }
    Ok(out)
}
