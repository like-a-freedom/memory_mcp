use super::{SurrealRegistryStore, bytes_value, map_storage_error, required_datetime, row_id};
use crate::error::MemoryError;
use crate::http::registry::models::{
    ControlAuditEvent, ExternalIdentity, IdentityAudit, IdentityAuditAction, SubjectVerifier,
};
use crate::http::registry::storage::IdentityStore;
use serde_json::{Value, json};

/// Sentinel the unlink transaction throws when the removal would leave an
/// Account with no identity at all. A refused removal has to be told apart from
/// an infrastructure failure, and a `THROW` reaches the adapter as storage text.
const LAST_IDENTITY_SENTINEL: &str = "last identity cannot be unlinked";

/// Query variables shared by both identity-change transactions, so the two call
/// sites cannot drift in which columns they write.
///
/// The identity id is bound once and used both as the `external_identity` record
/// id and as the `target_identity_id` column: an unbound id would silently write
/// a single `external_identity:NONE` row that the next link then collides with.
fn identity_audit_vars(event: &ControlAuditEvent) -> Value {
    json!({
        "account_id": event.account_id,
        "actor_kind": event.actor_kind.as_str(),
        "actor_principal": event.actor_principal,
        "action": event.action,
        "identity_id": event.target_identity_id.as_deref().unwrap_or_default(),
        "correlation_id": event.correlation_id,
        "occurred_at": event.occurred_at.to_rfc3339(),
    })
}

/// Classify the failure of a guarded identity-change transaction. The guard's
/// own sentinel is the refusal; everything else keeps the adapter's mapping, so a
/// unique-tuple violation still reads as a `Conflict` and a missing Account or
/// identity still reads as `NotFound`.
/// Token the replace transaction `THROW`s when the Account does not hold
/// exactly one identity. It is a token rather than message prose (see
/// `thrown_token`), and the script assembles it from split literals so a
/// parse-error echo of the transaction text can never carry the assembled
/// token and be misclassified as a refusal — that false match once cost a
/// full debugging round. The user-facing message lives in
/// `classify_identity_change_error`.
const REPLACE_GUARD_TOKEN: &str = "replace_guard";

fn classify_identity_change_error(context: &str, error: MemoryError) -> MemoryError {
    let message = error.to_string();
    if message.contains(LAST_IDENTITY_SENTINEL) {
        return MemoryError::Conflict("the account's last identity cannot be unlinked".into());
    }
    // Token match on storage text only, never message prose: a parse error
    // echoes the transaction source, so prose sentinels would false-match it.
    if matches!(&error, MemoryError::Storage(_)) && message.contains(REPLACE_GUARD_TOKEN) {
        return MemoryError::Conflict("replace requires exactly one existing identity".into());
    }
    map_storage_error(context, error)
}

fn decode_identity(row: &Value) -> Result<ExternalIdentity, MemoryError> {
    let verifier = bytes_value(row.get("subject_verifier").unwrap_or(&Value::Null))
        .ok_or_else(|| MemoryError::Storage("identity subject verifier is invalid".into()))?;
    Ok(ExternalIdentity {
        id: row_id(row, ""),
        issuer: row
            .get("issuer")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        subject_verifier: SubjectVerifier(verifier),
        account_id: row
            .get("account_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        created_at: required_datetime(row, "created_at")?,
    })
}

#[async_trait::async_trait]
impl IdentityStore for SurrealRegistryStore {
    async fn find_external_identities(
        &self,
        account_id: &str,
    ) -> Result<Vec<ExternalIdentity>, MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "SELECT * FROM type::table($table) WHERE account_id = $account_id ORDER BY created_at",
                Some(json!({"table": "external_identity", "account_id": account_id})),
            )
            .await
            .map_err(|error| map_storage_error("find external identities", error))?;
        rows.iter().map(decode_identity).collect()
    }

    async fn link_external_identity(
        &self,
        identity: &ExternalIdentity,
        audit: &IdentityAudit,
    ) -> Result<(), MemoryError> {
        // One transaction: the identity and the `identity_linked` row describing
        // it are written together, or neither is (ADR-0057). The row cannot be
        // derived later, because the identity it names is deletable.
        let event = ControlAuditEvent::identity_change(
            IdentityAuditAction::Linked,
            &identity.id,
            &identity.account_id,
            audit,
        );
        let mut vars = identity_audit_vars(&event);
        vars["issuer"] = json!(identity.issuer);
        vars["verifier"] = json!(hex::encode(identity.subject_verifier.0));
        vars["created_at"] = json!(identity.created_at.to_rfc3339());
        let script = "BEGIN TRANSACTION; \
            LET $account = SELECT id FROM type::record('account', $account_id) LIMIT 1; \
            IF array::len($account) = 0 { THROW 'account not found'; }; \
            CREATE type::record('external_identity', $identity_id) SET \
                id = $identity_id, issuer = $issuer, \
                subject_verifier = $verifier, account_id = $account_id, \
                created_at = type::datetime($created_at); \
            CREATE type::record('audit_event', $correlation_id) SET \
                account_id = $account_id, \
                actor_kind = $actor_kind, \
                actor_principal = $actor_principal, \
                action = $action, \
                target_identity_id = IF $identity_id = '' { NONE } ELSE { $identity_id }, \
                occurred_at = type::datetime($occurred_at), \
                correlation_id = $correlation_id; \
            COMMIT TRANSACTION;";
        self.handle()
            .query_json(script, Some(vars))
            .await
            .map_err(|error| classify_identity_change_error("link external identity", error))?;
        Ok(())
    }

    async fn unlink_external_identity(
        &self,
        account_id: &str,
        identity_id: &str,
        audit: &IdentityAudit,
    ) -> Result<(), MemoryError> {
        // The last-identity rule is enforced here rather than by the caller so
        // that the count and the delete share one transaction: two concurrent
        // removals can no longer both read two identities and both delete one
        // (ADR-0057).
        let event = ControlAuditEvent::identity_change(
            IdentityAuditAction::Unlinked,
            identity_id,
            account_id,
            audit,
        );
        let script = "BEGIN TRANSACTION; \
            LET $held = SELECT id FROM external_identity WHERE account_id = $account_id; \
            IF array::len($held) < 2 { THROW 'last identity cannot be unlinked'; }; \
            LET $removed = DELETE type::record('external_identity', $identity_id) \
                WHERE account_id = $account_id RETURN BEFORE; \
            IF array::len($removed) = 0 { THROW 'identity not found'; }; \
            CREATE type::record('audit_event', $correlation_id) SET \
                account_id = $account_id, \
                actor_kind = $actor_kind, \
                actor_principal = $actor_principal, \
                action = $action, \
                target_identity_id = IF $identity_id = '' { NONE } ELSE { $identity_id }, \
                occurred_at = type::datetime($occurred_at), \
                correlation_id = $correlation_id; \
            COMMIT TRANSACTION;";
        self.handle()
            .query_json(script, Some(identity_audit_vars(&event)))
            .await
            .map_err(|error| classify_identity_change_error("unlink external identity", error))?;
        Ok(())
    }

    async fn replace_external_identity(
        &self,
        new_identity: &ExternalIdentity,
        audit: &IdentityAudit,
    ) -> Result<(), MemoryError> {
        // One transaction: the removal, the addition and both audit rows
        // commit together, so the Account never has zero identities and two
        // racing replacements cannot both swap (ADR-0057 invitation
        // remediation). The exactly-one guard is the refusal; the unique-tuple
        // index stays the backstop the classifier reads as `Conflict`. A
        // replay of the same tuple is a guarded no-op.
        let linked = ControlAuditEvent::identity_change(
            IdentityAuditAction::Linked,
            &new_identity.id,
            &new_identity.account_id,
            audit,
        );
        let mut vars = identity_audit_vars(&linked);
        vars["issuer"] = json!(new_identity.issuer);
        vars["verifier"] = json!(hex::encode(new_identity.subject_verifier.0));
        vars["created_at"] = json!(new_identity.created_at.to_rfc3339());
        let script = "BEGIN TRANSACTION; \
            LET $account = SELECT id FROM type::record('account', $account_id) LIMIT 1; \
            IF array::len($account) = 0 { THROW 'account not found'; }; \
            LET $held = SELECT id, issuer, subject_verifier FROM external_identity \
                WHERE account_id = $account_id; \
            IF array::len($held) != 1 { THROW string::concat('replace_', 'guard'); }; \
            IF $held[0].issuer != $issuer OR $held[0].subject_verifier != $verifier { \
                DELETE type::record('external_identity', $held[0].id); \
                CREATE type::record('external_identity', $identity_id) SET \
                    id = $identity_id, issuer = $issuer, \
                    subject_verifier = $verifier, account_id = $account_id, \
                    created_at = type::datetime($created_at); \
                CREATE type::record('audit_event', \
                    string::concat('identity_unlinked_', record::id($held[0].id))) SET \
                    account_id = $account_id, \
                    actor_kind = $actor_kind, \
                    actor_principal = $actor_principal, \
                    action = 'identity_unlinked', \
                    target_identity_id = record::id($held[0].id), \
                    occurred_at = type::datetime($occurred_at), \
                    correlation_id = string::concat('identity_unlinked_', record::id($held[0].id)); \
                CREATE type::record('audit_event', $correlation_id) SET \
                    account_id = $account_id, \
                    actor_kind = $actor_kind, \
                    actor_principal = $actor_principal, \
                    action = $action, \
                    target_identity_id = $identity_id, \
                    occurred_at = type::datetime($occurred_at), \
                    correlation_id = $correlation_id; \
            }; \
            COMMIT TRANSACTION;";
        self.handle()
            .query_json(script, Some(vars))
            .await
            .map_err(|error| classify_identity_change_error("replace external identity", error))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A parse error echoes the transaction source, so it must never be
    /// mistaken for the guard's refusal: the script throws the token assembled
    /// from split literals, and only a real `THROW` carries it.
    #[test]
    fn a_parse_error_echo_is_not_a_replace_refusal() {
        let echoed = MemoryError::Storage(
            "query statement errors: statement 4: Parse error at `IF array::len($held) != 1 { \
             THROW string::concat('replace_', 'guard'); }`"
                .into(),
        );
        let classified = classify_identity_change_error("replace external identity", echoed);
        assert!(
            !matches!(classified, MemoryError::Conflict(_)),
            "an infrastructure failure must not read as a refusal"
        );
    }
}
