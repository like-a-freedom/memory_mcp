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

#[derive(PartialEq)]
pub(crate) struct Inventory(std::collections::BTreeMap<String, [u8; 32]>);

impl Inventory {
    pub(crate) fn digest(&self) -> String {
        let mut hash = Sha256::new();
        hash.update(b"memory-inventory-cbor-v2");
        for (name, digest) in &self.0 {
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
            let digest = match &self.engine {
                DbEngine::Local(db) | DbEngine::Mem(db) => table_digest(db, name).await?,
                DbEngine::Remote(db) => table_digest(db, name).await?,
            };
            inventory.insert(name.clone(), digest);
        }
        Ok(Inventory(inventory))
    }
}

async fn table_digest(db: &Surreal<impl Connection>, table: &str) -> Result<[u8; 32], MemoryError> {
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
            .query("SELECT * FROM $range LIMIT $limit")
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
        let broken = self.query_row_groups(r"
            RETURN [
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
                    LIMIT 1)
            ]",None,4).await.map_err(|_|incomplete())?;
        if broken.iter().any(|rows| !rows.is_empty()) {
            return Err(MemoryError::Unavailable("orphaned identity mapping".into()));
        }
        Ok(())
    }
}
