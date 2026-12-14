use crate::{MemoryError, cli::args::AgentUpgrade, config::SurrealConfigBuilder, operations::api};

pub async fn run(command: AgentUpgrade) -> Result<(), MemoryError> {
    let label = match &command {
        AgentUpgrade::Prepare(_) => "prepare",
        AgentUpgrade::Inspect(_) => "inspect",
        AgentUpgrade::Verify { .. } => "verify",
        AgentUpgrade::Rehearse(_) => "rehearse",
        AgentUpgrade::Convert { .. } => "convert",
        AgentUpgrade::Resume { .. } => "resume",
    };
    crate::logging::upgrade::run(label, execute(command)).await
}

async fn execute(command: AgentUpgrade) -> Result<(), MemoryError> {
    let binding = match &command {
        AgentUpgrade::Prepare(binding)
        | AgentUpgrade::Inspect(binding)
        | AgentUpgrade::Rehearse(binding)
        | AgentUpgrade::Convert { binding, .. }
        | AgentUpgrade::Resume { binding, .. }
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
    let migrate = async |db: &std::sync::Arc<crate::storage::SurrealDbClient>, ns: &str| {
        crate::bootstrap::stdio::apply_primary_catalog_for_maintenance(
            db,
            ns,
            false,
            false,
            crate::storage::v4_maintenance::RecoveryAuthorization::None,
        )
        .await
    };
    let report = match command {
        AgentUpgrade::Prepare(_) => {
            let result =
                api::prepare_primary(&binding.source, &binding.destination, config, migrate)
                    .await?;
            return output(&result);
        }
        AgentUpgrade::Inspect(_) => {
            api::inspect(&binding.source, &binding.destination, config).await?
        }
        AgentUpgrade::Verify { ref manifest, .. } => {
            api::verify(&binding.source, &binding.destination, config, manifest).await?
        }
        AgentUpgrade::Convert { .. } | AgentUpgrade::Resume { .. } | AgentUpgrade::Rehearse(_) => {
            let mode = match &command {
                AgentUpgrade::Convert { manifest, .. } => api::UpgradeMode::Convert(manifest),
                AgentUpgrade::Resume { manifest, .. } => api::UpgradeMode::Resume(manifest),
                _ => api::UpgradeMode::Rehearse,
            };
            api::upgrade_copy(mode, &binding.source, &binding.destination, config, migrate).await?
        }
    };
    output(&report)
}

fn output(report: &impl serde::Serialize) -> Result<(), MemoryError> {
    crate::logging::upgrade::phase("report");
    super::write_response(report).map_err(|error| MemoryError::Transient(error.to_string()))
}
