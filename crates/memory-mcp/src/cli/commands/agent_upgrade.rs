use crate::{MemoryError, cli::args::AgentUpgrade, config::SurrealConfigBuilder, operations::api};

pub async fn run(command: AgentUpgrade) -> Result<(), MemoryError> {
    let (binding, manifest) = match command {
        AgentUpgrade::Inspect(binding) => (binding, None),
        AgentUpgrade::Verify { binding, manifest } => (binding, Some(manifest)),
    };
    let config = SurrealConfigBuilder::new()
        .namespace(binding.namespace)
        .db_name(binding.database)
        .embedded(true)
        .credentials(
            std::env::var("SURREALDB_USERNAME").unwrap_or_else(|_| "root".into()),
            std::env::var("SURREALDB_PASSWORD").unwrap_or_else(|_| "root".into()),
        )
        .build()?;
    let report = match manifest {
        None => api::inspect(&binding.source, &binding.destination, config).await?,
        Some(path) => api::verify(&binding.source, &binding.destination, config, &path).await?,
    };
    super::write_response(&report).map_err(|error| MemoryError::Transient(error.to_string()))
}
