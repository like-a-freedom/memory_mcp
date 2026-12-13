use crate::{MemoryError, cli::args::AgentUpgrade, config::SurrealConfigBuilder, operations::api};

pub async fn run(command: AgentUpgrade) -> Result<(), MemoryError> {
    let AgentUpgrade::Inspect {
        source,
        destination,
        namespace,
        database,
    } = command;
    let config = SurrealConfigBuilder::new()
        .namespace(namespace)
        .db_name(database)
        .embedded(true)
        .credentials(
            std::env::var("SURREALDB_USERNAME").unwrap_or_else(|_| "root".into()),
            std::env::var("SURREALDB_PASSWORD").unwrap_or_else(|_| "root".into()),
        )
        .build()?;
    let report = api::inspect(&source, &destination, config).await?;
    super::write_response(&report).map_err(|error| MemoryError::Transient(error.to_string()))
}
