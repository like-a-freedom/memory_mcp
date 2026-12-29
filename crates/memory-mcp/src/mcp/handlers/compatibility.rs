//! In-process Rust methods retained for existing callers. Neither MCP catalog
//! registers these operations.

use super::{
    AssembleContextParams, ExplainParams, ExtractParams, IngestParams, InvalidateParams, Json,
    MemoryMcp, Parameters, ToolFailure, ToolResponse,
};
use crate::models::ExtractResult;

impl MemoryMcp {
    pub async fn ingest(
        &self,
        params: Parameters<IngestParams>,
    ) -> Result<Json<ToolResponse<String>>, ToolFailure> {
        crate::tools::ingest(self.service.as_ref(), params.0)
            .await
            .map(Json)
            .map_err(ToolFailure::from)
    }

    pub async fn explain(
        &self,
        params: Parameters<ExplainParams>,
    ) -> Result<Json<ToolResponse<serde_json::Value>>, ToolFailure> {
        crate::tools::explain(self.service.as_ref(), params.0)
            .await
            .map(Json)
            .map_err(ToolFailure::from)
    }

    pub async fn extract(
        &self,
        params: Parameters<ExtractParams>,
    ) -> Result<Json<ToolResponse<ExtractResult>>, ToolFailure> {
        #[cfg(feature = "streamable-http")]
        let _permit =
            match self.tenant.as_ref().map(|t| &t.extraction_semaphore) {
                Some(semaphore) => Some(semaphore.clone().acquire_owned().await.map_err(|_| {
                    Self::internal_error("extraction concurrency is shutting down")
                })?),
                None => None,
            };
        crate::tools::extract(self.service.as_ref(), params.0)
            .await
            .map(Json)
            .map_err(ToolFailure::from)
    }

    pub async fn invalidate(
        &self,
        params: Parameters<InvalidateParams>,
    ) -> Result<Json<ToolResponse<String>>, ToolFailure> {
        crate::tools::invalidate(self.service.as_ref(), params.0)
            .await
            .map(Json)
            .map_err(ToolFailure::from)
    }

    pub async fn assemble_context(
        &self,
        params: Parameters<AssembleContextParams>,
    ) -> Result<Json<ToolResponse<serde_json::Value>>, ToolFailure> {
        crate::tools::assemble_context(self.service.as_ref(), params.0)
            .await
            .map(Json)
            .map_err(ToolFailure::from)
    }
}
