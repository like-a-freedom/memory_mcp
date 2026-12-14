//! Adapt the local runtime to Memory's projection worker.
use crate::{error::MemoryError, memory::capabilities::deps::ExtractDeps, service::MemoryService};

pub async fn run_projection_pass(service: &MemoryService) -> Result<usize, MemoryError> {
    crate::memory::api::project_local(&ExtractDeps::from(service)).await
}
