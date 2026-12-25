//! Continuation across CLI invocations or HTTP replicas in the bound database.
//! Only the client has the random key for a handle. Never persist plaintext
//! query text, content, cursor credentials, or raw caller identifiers.
use super::{CAP, Handle, PER_OWNER, TTL};
use crate::logging::recall::RecallStage;
use crate::{MemoryError, storage::BoundDbClient};
use chacha20poly1305::{
    ChaCha20Poly1305, Key, KeyInit, Nonce,
    aead::{Aead, Generate},
};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[cfg(feature = "streamable-http")]
enum Issuance {
    Idle,
    Active,
    Retired,
}

pub(super) struct TenantHandles {
    #[cfg(feature = "streamable-http")]
    state: tokio::sync::RwLock<Issuance>,
    db: BoundDbClient,
    tenant: String,
    issuer: String,
}

impl TenantHandles {
    pub(super) fn new(db: BoundDbClient, tenant: &str) -> Self {
        Self {
            #[cfg(feature = "streamable-http")]
            state: tokio::sync::RwLock::new(Issuance::Idle),
            db,
            tenant: tenant.to_owned(),
            issuer: Uuid::new_v4().simple().to_string(),
        }
    }

    fn actor(&self, owner: &str) -> String {
        let mut h = Sha256::new();
        h.update(Sha256::digest(&self.tenant));
        h.update(owner);
        hex::encode(h.finalize())
    }

    pub(super) async fn save(&self, owner: &str, handle: &Handle) -> Result<String, MemoryError> {
        // Keep the HTTP eviction fence until the handle transaction commits.
        #[cfg(feature = "streamable-http")]
        let _issuance = {
            let mut state = self.state.write().await;
            if matches!(*state, Issuance::Retired) {
                return Err(MemoryError::Unavailable("recall runtime retired".into()));
            }
            *state = Issuance::Active;
            state
        };
        let entropy_error =
            |_| MemoryError::Unavailable("cannot generate recall credentials".into());
        let key = Key::try_generate().map_err(entropy_error)?;
        let nonce = Nonce::try_generate().map_err(entropy_error)?;
        let serialized = serde_json::to_vec(handle)
            .map_err(|_| MemoryError::Storage("invalid recall state".into()))?;
        let encrypted = ChaCha20Poly1305::new(&key)
            .encrypt(&nonce, serialized.as_ref())
            .map_err(|_| MemoryError::Storage("cannot seal recall state".into()))?;
        let sealed = hex::encode([nonce.as_slice(), &encrypted].concat());
        let vars = json!({"key":hex::encode(Sha256::digest(key)),"actor":self.actor(owner),"issuer":self.issuer,
            "sealed":sealed,"ttl":TTL.as_secs(),"per_actor":PER_OWNER-1,"capacity":CAP-1});
        let sql = r"
            UPSERT recall_admission:quota SET sequence = (sequence ?? 0) + 1;
            LET $stamp = time::now();
            DELETE recall_handle WHERE expires <= $stamp;
            LET $personal = SELECT id, touched FROM recall_handle WHERE actor = $actor ORDER BY touched DESC, id DESC START $per_actor;
            DELETE $personal.id;
            LET $overflow = SELECT id, touched FROM recall_handle ORDER BY touched DESC, id DESC START $capacity;
            DELETE $overflow.id;
            CREATE type::record('recall_handle',$key) SET actor=$actor, issuer=$issuer,
                expires=$stamp + duration::from_secs($ttl), touched=$stamp, sealed=$sealed;
";
        RecallStage::HandleSave
            .measure(self.db.transaction_query(sql, Some(vars)))
            .await?;
        Ok(hex::encode(key))
    }

    pub(super) async fn lookup(
        &self,
        owner: &str,
        token: &str,
    ) -> Result<Option<Handle>, MemoryError> {
        let mut key = [0u8; 32];
        #[cfg(feature = "streamable-http")]
        let _issuance = {
            let state = self.state.read().await;
            if matches!(*state, Issuance::Retired) {
                return Ok(None);
            }
            state
        };
        if token.len() != 64 || hex::decode_to_slice(token, &mut key).is_err() {
            return Ok(None);
        }
        let rows = RecallStage::HandleLookup
            .measure(self.db.query_rows(
                "UPDATE type::record('recall_handle',$key) SET touched=time::now()
             WHERE actor=$actor AND expires>time::now() RETURN sealed",
                Some(json!({"key":hex::encode(Sha256::digest(key)),"actor":self.actor(owner)})),
            ))
            .await?;
        let Some(sealed) = rows.first().and_then(|r| r["sealed"].as_str()) else {
            return Ok(None);
        };
        let Some(raw) = hex::decode(sealed).ok().filter(|v| v.len() >= 12) else {
            return Ok(None);
        };
        let (nonce, ciphertext) = raw.split_at(12);
        let nonce: &[u8; 12] = nonce
            .try_into()
            .map_err(|_| MemoryError::Storage("invalid recall nonce".into()))?;
        Ok(ChaCha20Poly1305::new((&key).into())
            .decrypt(nonce.into(), ciphertext)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok()))
    }

    #[cfg(feature = "streamable-http")]
    pub(super) async fn retire(&self) -> Result<(), MemoryError> {
        let mut state = self.state.write().await;
        let previous = std::mem::replace(&mut *state, Issuance::Retired);
        if matches!(previous, Issuance::Idle) {
            return Ok(());
        }
        self.db
            .query(
                "DELETE recall_handle WHERE issuer=$issuer",
                Some(json!({"issuer":self.issuer})),
            )
            .await?;
        Ok(())
    }
}
