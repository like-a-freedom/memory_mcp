use crate::{MemoryError, cli::args::AgentUpgrade, config::SurrealConfigBuilder, operations::api};

pub async fn run(command: AgentUpgrade) -> Result<(), MemoryError> {
    let binding = match &command {
        AgentUpgrade::Inspect(binding)
        | AgentUpgrade::Rehearse(binding)
        | AgentUpgrade::Verify { binding, .. } => binding,
    };
    let config = SurrealConfigBuilder::new()
        .namespace(&binding.namespace)
        .db_name(&binding.database)
        .embedded(true)
        .credentials(
            std::env::var("SURREALDB_USERNAME").unwrap_or_else(|_| "root".into()),
            std::env::var("SURREALDB_PASSWORD").unwrap_or_else(|_| "root".into()),
        )
        .build()?;
    let report = match command {
        AgentUpgrade::Inspect(_) => {
            api::inspect(&binding.source, &binding.destination, config).await?
        }
        AgentUpgrade::Verify { ref manifest, .. } => {
            api::verify(&binding.source, &binding.destination, config, manifest).await?
        }
        AgentUpgrade::Rehearse(_) => {
            api::rehearse(
                &binding.source,
                &binding.destination,
                config,
                async |db, ns| {
                    crate::bootstrap::stdio::apply_primary_catalog_for_maintenance(
                        db,
                        ns,
                        false,
                        false,
                        crate::storage::v4_maintenance::RecoveryAuthorization::None,
                    )
                    .await
                },
            )
            .await?
        }
    };
    super::write_response(&report).map_err(|error| MemoryError::Transient(error.to_string()))
}
