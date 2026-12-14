use super::{EmbeddingStateStatus, LogLevel, MemoryError, ReembedJob};
use serde_json::json;

impl ReembedJob<'_> {
    /// Drops the embedding HNSW index in the active namespace.
    ///
    /// The DDL and its idempotency rule live in [`ReembedStoreClient`](crate::embedding::reembed_store::ReembedStoreClient);
    /// this method only orchestrates logging around the call.
    pub(super) async fn remove_embedding_index(&self, namespace: &str) -> Result<(), MemoryError> {
        use crate::embedding::reembed_store::{EMBEDDING_INDEX_NAME, IndexRemoval};
        self.logger.log(
            std::collections::HashMap::from([
                ("op".to_string(), json!("reembed.index_drop_start")),
                ("namespace".to_string(), json!(namespace)),
                ("index".to_string(), json!(EMBEDDING_INDEX_NAME)),
            ]),
            LogLevel::Info,
        );

        match self.store.remove_embedding_index().await {
            Ok(IndexRemoval::Removed) => {
                self.logger.log(
                    std::collections::HashMap::from([
                        ("op".to_string(), json!("reembed.index_dropped")),
                        ("namespace".to_string(), json!(namespace)),
                        ("index".to_string(), json!(EMBEDDING_INDEX_NAME)),
                    ]),
                    LogLevel::Info,
                );
                Ok(())
            }
            Ok(IndexRemoval::AlreadyAbsent) => {
                self.logger.log(
                    std::collections::HashMap::from([
                        ("op".to_string(), json!("reembed.index_already_absent")),
                        ("namespace".to_string(), json!(namespace)),
                        ("index".to_string(), json!(EMBEDDING_INDEX_NAME)),
                    ]),
                    LogLevel::Info,
                );
                Ok(())
            }
            Err(err) => {
                self.logger.log(
                    std::collections::HashMap::from([
                        ("op".to_string(), json!("reembed.index_drop_failed")),
                        ("namespace".to_string(), json!(namespace)),
                        ("index".to_string(), json!(EMBEDDING_INDEX_NAME)),
                        ("error".to_string(), json!(err.to_string())),
                    ]),
                    err.log_level(),
                );
                Err(err)
            }
        }
    }

    /// Creates the embedding HNSW index in the active namespace with the
    /// target dimension. The DDL lives in [`ReembedStoreClient`](crate::embedding::reembed_store::ReembedStoreClient).
    pub(super) async fn define_embedding_index(
        &self,
        namespace: &str,
        dimension: usize,
    ) -> Result<(), MemoryError> {
        use crate::embedding::reembed_store::EMBEDDING_INDEX_NAME;
        self.logger.log(
            std::collections::HashMap::from([
                ("op".to_string(), json!("reembed.index_create_start")),
                ("namespace".to_string(), json!(namespace)),
                ("index".to_string(), json!(EMBEDDING_INDEX_NAME)),
                ("dimension".to_string(), json!(dimension)),
            ]),
            LogLevel::Info,
        );

        self.store.define_embedding_index(dimension).await
    }

    pub(super) async fn restore_semantic_readiness(
        &self,
        target_signature: &str,
        target_dimension: usize,
    ) -> Result<(), MemoryError> {
        let namespace = self.store.namespace();
        self.write_embedding_state(EmbeddingStateStatus::Rebuilding, None)
            .await?;
        self.remove_embedding_index(namespace).await?;
        self.define_embedding_index(namespace, target_dimension)
            .await
            .map_err(|err| {
                MemoryError::Storage(format!(
                    "failed to restore embedding index in namespace {namespace}: {err}"
                ))
            })?;
        self.write_embedding_state(EmbeddingStateStatus::Ready, Some(target_signature))
            .await?;
        Ok(())
    }
}
