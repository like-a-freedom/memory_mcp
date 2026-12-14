//! Offline inventory over a bound database. Only the server catalog supplies
//! table names. Range endpoints and row hashes retain native SurrealDB types.
use super::{DbEngine, SurrealDbClient};
use crate::MemoryError;
use sha2::{Digest, Sha256};
use std::ops::Bound;
use surrealdb::{
    Connection, Surreal,
    types::{RecordId, RecordIdKey, RecordIdKeyRange, Value, cbor},
};

fn incomplete() -> MemoryError {
    MemoryError::Storage("incomplete offline inventory".into())
}

#[derive(PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Inventory(std::collections::BTreeMap<String, [u8; 32]>);

impl Inventory {
    /// Only converter bookkeeping and ephemeral client handles can change
    /// after reconciliation. Quota counters, receipts and jobs stay pinned.
    pub(crate) fn finalized(mut self) -> Self {
        self.0.remove("agent_upgrade_journal");
        self.0
            .insert("recall_handle".into(), Sha256::digest([]).into());
        self
    }

    #[cfg(feature = "streamable-http")]
    pub(crate) fn without_journal(mut self) -> Self {
        self.0.remove("agent_upgrade_journal");
        self
    }

    #[cfg(feature = "streamable-http")]
    pub(crate) fn expect_credential_upgrade(&mut self, sessions: Option<[u8; 32]>) {
        if let Some(expected) = sessions {
            self.0.insert("control_plane_session".into(), expected);
        }
        // 062 creates an empty authority table, never an authorization.
        self.0
            .entry("api_key_authority".into())
            .or_insert_with(|| Sha256::digest([]).into());
    }

    pub(crate) fn digest(&self) -> String {
        self.digest_including(|_| true)
    }

    pub(crate) fn digest_including(&self, include: impl Fn(&str) -> bool) -> String {
        let mut hash = Sha256::new();
        hash.update(b"memory-inventory-cbor-v2");
        for (name, digest) in self.tables().filter(|(name, _)| include(name)) {
            hash.update(Sha256::digest(name.as_bytes()));
            hash.update(digest);
        }
        hex::encode(hash.finalize())
    }

    pub(crate) fn tables(&self) -> impl Iterator<Item = (&str, &[u8; 32])> {
        self.0.iter().map(|(name, digest)| (name.as_str(), digest))
    }
}

impl SurrealDbClient {
    // Exclude only the identities whose creation was journaled in the
    // mapping transaction. Hash all original rows in the same native order.
    pub(crate) async fn original_mapping_digest(
        &self,
        table: &str,
    ) -> Result<[u8; 32], MemoryError> {
        self.inventory_table(table, "SELECT * FROM $range WHERE !record::exists(type::record('agent_upgrade_journal',['added',id])) LIMIT $limit").await
    }

    #[cfg(feature = "streamable-http")]
    pub(crate) async fn sessions_after_auth_reset(&self) -> Result<[u8; 32], MemoryError> {
        self.inventory_table(
            "control_plane_session",
            "SELECT *, d'1970-01-01T00:00:00Z' AS auth_time FROM $range LIMIT $limit",
        )
        .await
    }

    async fn inventory_table(
        &self,
        name: &str,
        query: &'static str,
    ) -> Result<[u8; 32], MemoryError> {
        match &self.engine {
            DbEngine::Local(db) | DbEngine::Mem(db) => table_digest(db, name, query).await,
            DbEngine::Remote(db) => table_digest(db, name, query).await,
        }
    }

    pub(crate) async fn inventory(&self) -> Result<Inventory, MemoryError> {
        let info = self
            .maintenance_query("INFO FOR DB", None)
            .await
            .map_err(|_| incomplete())?;
        let info = info.as_array().and_then(|v| v.first()).unwrap_or(&info);
        let names = info["tables"]
            .as_object()
            .ok_or_else(incomplete)?
            .keys()
            .collect::<Vec<_>>();
        let mut inventory = std::collections::BTreeMap::new();
        for name in names {
            let digest = self
                .inventory_table(name, "SELECT * FROM $range LIMIT $limit")
                .await?;
            inventory.insert(name.clone(), digest);
        }
        Ok(Inventory(inventory))
    }
}

async fn table_digest(
    db: &Surreal<impl Connection>,
    table: &str,
    query: &'static str,
) -> Result<[u8; 32], MemoryError> {
    let mut hash = Sha256::new();
    let mut start = Bound::Unbounded;
    const PAGE: usize = 64;
    loop {
        let range = RecordId::new(
            table,
            RecordIdKey::Range(Box::new(RecordIdKeyRange {
                start: start.clone(),
                end: Bound::Unbounded,
            })),
        );
        let mut response = db
            .query(query)
            .bind(("range", range))
            .bind(("limit", PAGE))
            .await
            .map_err(|_| incomplete())?
            .check()
            .map_err(|_| incomplete())?;
        let Value::Array(rows) = response.take::<Value>(0).map_err(|_| incomplete())? else {
            return Err(incomplete());
        };
        for row in rows.iter() {
            let Value::Object(object) = row else {
                return Err(incomplete());
            };
            let Some(Value::RecordId(id)) = object.get("id") else {
                return Err(incomplete());
            };
            if id.table.as_str() != table || start == Bound::Excluded(id.key.clone()) {
                return Err(incomplete());
            }
            start = Bound::Excluded(id.key.clone());
            let mut encoded = Vec::new();
            cbor::write_cbor_v2(row, &mut encoded);
            hash.update(Sha256::digest(encoded));
        }
        if rows.len() < PAGE {
            break;
        }
    }
    Ok(hash.finalize().into())
}

impl super::BoundDbClient {
    /// Mapping walks validate every owner in the forward direction. Check
    /// reverse links too, including historical projections and withdrawn rows.
    pub(crate) async fn verify_identity_links(&self) -> Result<(), MemoryError> {
        let broken = self.query(r"
            RETURN array::flatten([
                (SELECT VALUE true FROM agent_source_identity WHERE
                    !string::starts_with(episode_id, 'episode:')
                    OR !record::exists(type::record('episode',string::slice(episode_id,8)))
                    LIMIT 1),
                (SELECT VALUE true FROM agent_assertion_projection WHERE
                    !string::starts_with(claim_id,'claim:')
                    OR !record::exists(type::record('claim',string::slice(claim_id,6)))
                    OR array::len((SELECT VALUE id FROM agent_assertion_identity WHERE public_id=$parent.public_id LIMIT 1))=0
                    LIMIT 1),
                (SELECT VALUE true FROM agent_assertion_identity WHERE
                    !string::matches(public_id,/^claim_[A-Za-z0-9_]+$/)
                    OR array::len((SELECT VALUE id FROM agent_assertion_projection WHERE public_id=$parent.public_id LIMIT 1))=0
                    LIMIT 1),
                (SELECT VALUE true FROM claim WHERE
                    array::len((SELECT VALUE id FROM agent_source_identity WHERE episode_id=$parent.source_episode_id LIMIT 1))=0
                    OR (SELECT VALUE source_episode FROM fact WHERE fact_id=$parent.source_fact_id LIMIT 2) != [source_episode_id]
                    LIMIT 1),
                (SELECT VALUE true FROM claim_relation WHERE
                    !record::exists(type::record('claim',string::slice(left_claim_id,6)))
                    OR !record::exists(type::record('claim',string::slice(right_claim_id,6)))
                    LIMIT 1),
                (SELECT VALUE true FROM agent_source_dependency WHERE
                    source_id = target_source_id
                    OR (SELECT VALUE public_id FROM agent_source_identity WHERE public_id=$parent.source_id LIMIT 1) != [source_id]
                    OR ((SELECT VALUE public_id FROM agent_source_identity WHERE public_id=$parent.target_source_id LIMIT 1) != [target_source_id]
                        AND (SELECT VALUE public_id FROM agent_assertion_identity WHERE public_id=$parent.target_source_id LIMIT 1) != [target_source_id])
                    LIMIT 1),
                (SELECT VALUE true FROM agent_request_item WHERE
                    (SELECT VALUE request_id FROM agent_request WHERE request_id=$parent.request_id LIMIT 1) != [request_id]
                    OR (source_id IS NONE) = (rejection_code IS NONE)
                    OR (source_id IS NOT NONE AND
                        (SELECT VALUE public_id FROM agent_source_identity WHERE public_id=$parent.source_id LIMIT 1) != [source_id])
                    LIMIT 1),
                (SELECT VALUE true FROM event_projection_job WHERE processing_version IS NOT NONE
                    AND (episode_id IS NONE OR
                        (SELECT VALUE episode_id FROM agent_source_identity WHERE episode_id=$parent.episode_id LIMIT 1) != [episode_id])
                    LIMIT 1)
            ])",None).await.map_err(|_|incomplete())?;
        if broken != serde_json::json!([]) {
            crate::logging::upgrade::reason("orphaned_identity");
            return Err(MemoryError::Unavailable("orphaned identity mapping".into()));
        }
        self.verify_withdrawals().await?;
        self.verify_revision_clock().await
    }

    async fn verify_revision_clock(&self) -> Result<(), MemoryError> {
        // Migration 056 enforces unique integer revisions. N distinct entries
        // in 1..=N prove continuity without shipping the ledger to the client.
        let result = self.query(r"
            SELECT VALUE true FROM knowledge_revision_clock:active WHERE
                latest_revision >= 0
                AND latest_revision = ((SELECT VALUE count() FROM knowledge_revision GROUP ALL)[0] ?? 0)
                AND array::len((SELECT VALUE true FROM knowledge_revision WHERE
                    revision < 1 OR revision > $parent.latest_revision LIMIT 1)) = 0
                AND (latest_revision = 0 OR
                    (SELECT VALUE recorded_at FROM knowledge_revision WHERE
                        revision = $parent.latest_revision LIMIT 1) = [last_recorded_at])",
            None,
        ).await.map_err(|_| incomplete())?;
        if result != serde_json::json!([true]) {
            crate::logging::upgrade::reason("revision_ledger_mismatch");
            return Err(MemoryError::Unavailable(
                "inconsistent knowledge revision ledger".into(),
            ));
        }
        Ok(())
    }

    // A byte-identical copy can still contain an orphaned withdrawal or a
    // reactivated record. Both directions must agree before retiring handles.
    async fn verify_withdrawals(&self) -> Result<(), MemoryError> {
        let broken = self.query(r"
            RETURN [
                (SELECT VALUE true FROM agent_source_identity WHERE withdrawal_revision IS NOT NONE
                    AND (SELECT VALUE affected_record_ids FROM knowledge_revision
                        WHERE revision = $parent.withdrawal_revision AND operation_kind = 'source_withdrawn'
                        AND recorded_at = $parent.withdrawn_at LIMIT 1) != [[public_id]] LIMIT 1),
                (SELECT VALUE true FROM agent_claim_withdrawal WHERE
                    (SELECT VALUE affected_record_ids FROM knowledge_revision
                        WHERE revision = $parent.revision AND operation_kind = 'claim_withdrawn'
                        AND recorded_at = $parent.withdrawn_at LIMIT 1) != [[record::id(id)]]
                    OR (SELECT VALUE (SELECT VALUE [source_episode_id, subject_key, comparison_key_hash]
                            FROM type::record('claim',string::slice($parent.claim_id,6)))[0]
                        FROM agent_assertion_projection WHERE public_id = record::id($parent.id) LIMIT 1)
                        != [[source_episode_id, subject_key, comparison_key_hash]] LIMIT 1),
                (SELECT VALUE true FROM knowledge_revision WHERE operation_kind = 'source_withdrawn'
                    AND (SELECT VALUE withdrawal_revision FROM agent_source_identity
                        WHERE public_id = $parent.affected_record_ids[0] LIMIT 1) != [revision] LIMIT 1),
                (SELECT VALUE true FROM knowledge_revision WHERE operation_kind = 'claim_withdrawn'
                    AND (SELECT VALUE revision FROM agent_claim_withdrawal
                        WHERE id = type::record('agent_claim_withdrawal',$parent.affected_record_ids[0])
                        LIMIT 1) != [revision] LIMIT 1)
            ]",None).await.map_err(|_|incomplete())?;
        if broken != serde_json::json!([[], [], [], []]) {
            crate::logging::upgrade::reason("withdrawal_audit_mismatch");
            return Err(MemoryError::Unavailable(
                "inconsistent withdrawal audit".into(),
            ));
        }
        Ok(())
    }
}

impl super::BoundDbClient {
    // Revisit pages from the start on resume. The journal pins the committed
    // public IDs for each input range, so replay can never silently replace one.
    pub(crate) async fn commit_mapping_page(
        &self,
        journal: bool,
        phase: &str,
        last_key: Option<&str>,
        mutation: &str,
        mut vars: serde_json::Value,
    ) -> Result<(), MemoryError> {
        if !journal {
            return self.transaction_query(mutation, Some(vars)).await;
        }
        let (outputs, keys) = match phase {
            "episode" => (
                "SELECT episode_id, public_id FROM agent_source_identity WHERE episode_id IN $mappings.episode_id ORDER BY episode_id",
                "(SELECT VALUE id FROM agent_source_identity WHERE episode_id IN $mappings.episode_id)",
            ),
            "claim" => (
                "SELECT claim_id, public_id FROM agent_assertion_projection WHERE claim_id IN $__assertion_mappings.claim_id ORDER BY claim_id",
                "array::concat(
                    (SELECT VALUE id FROM agent_assertion_identity WHERE assertion_key IN $__assertion_mappings.key),
                    (SELECT VALUE id FROM agent_assertion_projection WHERE claim_id IN $__assertion_mappings.claim_id))",
            ),
            _ => return Err(incomplete()),
        };
        let rows = vars[if phase == "episode" {
            "mappings"
        } else {
            "__assertion_mappings"
        }]
        .as_array()
        .ok_or_else(incomplete)?
        .len();
        vars["phase"] = phase.into();
        vars["last_key"] = last_key.ok_or_else(incomplete)?.into();
        let sql = format!(
            r"LET $track = (SELECT VALUE track_extensions FROM agent_upgrade_journal:primary)[0] = true;
            LET $existing_keys = IF $track {{ {keys} }} ELSE {{ [] }};
            {};
            IF $track {{
                FOR $new_key IN {keys} {{
                    IF $new_key NOT IN $existing_keys {{
                        CREATE type::record('agent_upgrade_journal',['added',$new_key]) SET added=true;
                    }};
                }};
            }};
            LET $page = type::record('agent_upgrade_journal',[$phase,$last_key]);
            LET $digest = crypto::sha256(encoding::json::encode(({outputs})));
            LET $prior = SELECT VALUE digest FROM $page;
            IF array::len($prior) = 0 {{
                CREATE $page SET digest=$digest;
                UPDATE ONLY agent_upgrade_journal:primary SET phase=$phase, last_key=$last_key, digest=$digest;
            }} ELSE IF $prior[0] != $digest {{
                THROW 'committed identity range changed';
            }};",
            mutation.trim_end_matches(';')
        );
        self.transaction_query(&sql, Some(vars))
            .await
            .map_err(|_| {
                crate::logging::upgrade::reason("mapping_transaction_failed");
                MemoryError::Storage("identity page or checkpoint failed".into())
            })?;
        crate::logging::upgrade::checkpoint(rows);
        Ok(())
    }
}
