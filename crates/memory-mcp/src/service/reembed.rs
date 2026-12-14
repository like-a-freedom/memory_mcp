//! Compose one immutable embedding target and tenant-bound adapters per pass.
use super::{
    MemoryService,
    reembed_options::{ReembedOptions, ReembedOutcome},
    reembed_progress::ReembedProgressReporter,
};
use crate::{
    MemoryError,
    embedding::{
        api::{ReembedJob, ReembedSummary},
        infra::FactVectorAdapter,
        reembed_store::ReembedStoreClient,
        state_store::EmbeddingStateStoreClient,
    },
};
use tokio_util::sync::CancellationToken;

impl MemoryService {
    pub async fn reembed_all_facts(
        &self,
        options: &ReembedOptions,
        progress: &dyn ReembedProgressReporter,
        cancel_token: &CancellationToken,
    ) -> Result<(ReembedSummary, ReembedOutcome), MemoryError> {
        let target = self.embedding_runtime_snapshot();
        let generator = crate::embedding::service::ProviderGeneration::new(
            target.provider.clone(),
            self.logger.clone(),
        );
        let vectors = FactVectorAdapter::new(self.db_client.clone(), self.active_namespace.clone());
        ReembedJob {
            store: ReembedStoreClient::new(self.db_client.clone(), self.active_namespace.clone()),
            states: EmbeddingStateStoreClient::new(
                self.db_client.clone(),
                self.active_namespace.clone(),
            ),
            generator: &generator,
            vectors: &vectors,
            target,
            logger: &self.logger,
        }
        .run(options, progress, cancel_token)
        .await
    }
}

#[cfg(test)]
mod tests;
