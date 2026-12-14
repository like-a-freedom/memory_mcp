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

use crate::storage::migrations::{Inventory, incomplete};

impl SurrealDbClient {
    pub(in crate::storage) async fn inventory_table(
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
