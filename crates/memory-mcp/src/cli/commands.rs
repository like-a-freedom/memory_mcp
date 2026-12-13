//! CLI command handlers — thin adapters that build service inputs from clap
//! `*Args`, delegate to the service layer, and print structured JSON responses.

use std::io::Write;

mod agent;
pub mod agent_upgrade;
pub use agent::{run_recall, run_remember, run_retract};
pub mod assemble_context;
pub mod explain;
pub mod extract;
pub mod import;
pub mod ingest;
pub mod init;
pub mod invalidate;
pub mod resolve;
pub mod surrealdb_v4_maintenance;

#[cfg(all(feature = "streamable-http", feature = "control-plane"))]
pub mod admin;

pub use crate::service::cli::lifecycle::run as run_lifecycle;
pub use crate::service::cli::lifecycle_capture::run as run_lifecycle_capture;
pub use crate::service::cli::lifecycle_recall::run as run_lifecycle_recall;
pub use assemble_context::run as run_assemble_context;
pub use explain::run as run_explain;
pub use extract::run as run_extract;
pub use import::run as run_import;
pub use ingest::run as run_ingest;
pub use invalidate::run as run_invalidate;
pub use resolve::run as run_resolve;
pub use surrealdb_v4_maintenance::run as run_surrealdb_v4_maintenance;

#[cfg(all(feature = "streamable-http", feature = "control-plane"))]
pub use admin::run as run_admin;

/// Write a tool response as pretty JSON to stdout, followed by a trailing newline.
pub(crate) fn write_response<T: serde::Serialize>(response: &T) -> std::io::Result<()> {
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    serde_json::to_writer_pretty(&mut handle, response)?;
    writeln!(handle)?;
    Ok(())
}
