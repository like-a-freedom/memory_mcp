use std::io::Read;

use crate::MemoryError;
use crate::cli::args::AgentArgs;
use crate::memory::api::{
    PolicyTagVisibility, RecallPages, RememberAuthority, RetractAuthority, RetractOutcome,
};
use crate::memory::episode_store::EpisodeStoreClient;
use crate::service::MemoryService;
use crate::tools::agent::{self, AgentError, MAX_ARGUMENT_BYTES, WriteReceipt};
use crate::tools::params::{RecallParams, parse_remember};
use serde_json::Value;

struct Local;

#[async_trait::async_trait]
impl RememberAuthority for Local {
    fn owner(&self) -> &str {
        "local"
    }
    fn reference_tags(&self) -> Option<&[String]> {
        Some(&[])
    }
    async fn authorize(&self) -> Result<(), MemoryError> {
        Ok(())
    }
}

#[async_trait::async_trait]
impl RetractAuthority for Local {
    async fn withdrawal_tags(&self) -> Result<Vec<String>, MemoryError> {
        Ok(vec![])
    }
}

async fn input(args: AgentArgs) -> Result<Value, AgentError> {
    tokio::task::spawn_blocking(move || {
        let invalid = || AgentError::invalid("input", "Supply one JSON request of at most 8 MiB.");
        let reader: Box<dyn Read> = match args.file {
            Some(path) => Box::new(std::fs::File::open(path).map_err(|_| invalid())?),
            None => Box::new(std::io::stdin().lock()),
        };
        let mut bytes = Vec::new();
        reader
            .take(MAX_ARGUMENT_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| invalid())?;
        if bytes.len() > MAX_ARGUMENT_BYTES {
            return Err(invalid());
        }
        serde_json::from_slice(&bytes).map_err(|_| invalid())
    })
    .await
    .map_err(|_| MemoryError::Transient("input unavailable".into()))?
}

fn output<T: serde::Serialize>(
    result: Result<T, AgentError>,
    complete: impl FnOnce(&T) -> bool,
) -> Result<(), MemoryError> {
    let success = match result {
        Ok(value) => {
            super::write_response(&value).map_err(|e| MemoryError::Transient(e.to_string()))?;
            complete(&value)
        }
        Err(error) => {
            super::write_response(&error).map_err(|e| MemoryError::Transient(e.to_string()))?;
            false
        }
    };
    if success {
        Ok(())
    } else {
        Err(MemoryError::Validation(
            "Request incomplete. Check the JSON response.".into(),
        ))
    }
}

pub async fn run_remember(service: &MemoryService, args: AgentArgs) -> Result<(), MemoryError> {
    let result = async {
        let (batch, _) = parse_remember(input(args).await?, MAX_ARGUMENT_BYTES)
            .map_err(|(field, msg)| AgentError::invalid(field, msg))?;
        agent::remember(service, &Local, &batch).await
    }
    .await;
    output(result, |batch| {
        batch
            .results
            .iter()
            .all(|item| matches!(item, WriteReceipt::Stored { .. }))
    })
}

pub async fn run_retract(service: &MemoryService, args: AgentArgs) -> Result<(), MemoryError> {
    let result = async {
        agent::withdraw(
            &EpisodeStoreClient::from(service),
            &Local,
            input(args).await?,
        )
        .await
    }
    .await;
    output(result, |batch| {
        batch
            .results
            .iter()
            .all(|item| item.status != RetractOutcome::Unavailable)
    })
}

pub async fn run_recall(service: &MemoryService, args: AgentArgs) -> Result<(), MemoryError> {
    let result = async {
        let request = RecallParams::parse(input(args).await?)?;
        #[cfg(feature = "streamable-http")]
        let pages = RecallPages::for_tenant(service.into(), "local-cli");
        #[cfg(not(feature = "streamable-http"))]
        let pages = RecallPages::new(service.into());
        let page = pages
            .recall(Local.owner(), &PolicyTagVisibility::new(vec![]), request)
            .await?;
        Ok(page.payload()?)
    }
    .await;
    output(result, |_| true)
}
